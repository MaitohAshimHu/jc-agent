use std::io::{self, Write};

use anyhow::Result;
use inquire::{Confirm, Select};
use serde_json::Value;

use super::{load_key, select_startup_model, AgentSession, ApprovalDecision, ToolApprover};
use crate::{
    mcp::{McpManager, ToolProfile},
    storage::db::{Database, SavedChat},
};

pub async fn run(
    db: &Database,
    alias: Option<&str>,
    project: Option<String>,
    saved: Option<SavedChat>,
) -> Result<()> {
    let model = select_startup_model(db, alias)?;
    let api_key = load_key(&model)?;
    let mut session = AgentSession::new(model, api_key, McpManager::start(db).await?);
    session.configure_chat(saved, db.list_models()?);
    for message in session.history() {
        if let Some(content) = &message.content {
            println!("{}: {content}", message.role);
        }
    }
    session.project_prompt = project;
    session.skill_prompt = db
        .list_skills()?
        .into_iter()
        .find(|skill| skill.is_active)
        .map(|skill| skill.system_prompt);
    let result = read_commands(db, &mut session).await;
    let shutdown = session.shutdown().await;
    result.and(shutdown)
}

async fn read_commands(db: &Database, session: &mut AgentSession) -> Result<()> {
    loop {
        print!("[{}] > ", session.active_model().alias);
        io::stdout().flush()?;
        let (read, line) = tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            let read = io::stdin().read_line(&mut line)?;
            Ok::<_, io::Error>((read, line))
        })
        .await??;
        if read == 0 {
            return Ok(());
        }

        match line.trim() {
            "" => {}
            "/exit" => return Ok(()),
            "/clear" => {
                session.clear_history()?;
                println!("Conversation cleared.");
            }
            "/tools" => {
                if session.tools().is_empty() {
                    println!("No active MCP tools.");
                }
                for tool in session.tools() {
                    println!("{}", tool.function.name);
                }
            }
            "/model" => {
                if let Err(error) = select_model(db, session).await {
                    eprintln!("Could not switch model: {error:#}");
                }
            }
            input if input.starts_with('/') => {
                println!("Commands: /model, /tools, /clear, /exit");
            }
            input => match session
                .send_user_message(input, &mut PlainApprover, || ToolProfile::All, None)
                .await
            {
                Ok(reply) if !reply.is_empty() => println!("{reply}"),
                Ok(_) => {}
                Err(error) => eprintln!("{error:#}"),
            },
        }
    }
}

async fn select_model(db: &Database, session: &mut AgentSession) -> Result<()> {
    let mut models = db.list_models()?;
    if models.is_empty() {
        println!("No saved models.");
        return Ok(());
    }
    let current = session.active_model().id.clone();
    let selection = tokio::task::spawn_blocking(move || {
        let cursor = models
            .iter()
            .position(|model| model.id == current)
            .unwrap_or(0);
        let aliases = models.iter().map(|model| model.alias.as_str()).collect();
        match Select::new("Model", aliases)
            .with_starting_cursor(cursor)
            .raw_prompt()
        {
            Ok(choice) => Ok(Some(models.swap_remove(choice.index))),
            Err(inquire::InquireError::OperationCanceled) => Ok(None),
            Err(error) => Err(error),
        }
    })
    .await??;
    if let Some(model) = selection {
        let key = load_key(&model)?;
        session.switch_model(model, key);
    }
    Ok(())
}

struct PlainApprover;

impl ToolApprover for PlainApprover {
    async fn approve(
        &mut self,
        _call_id: &str,
        name: &str,
        args: &Value,
    ) -> Result<ApprovalDecision> {
        let prompt = format!("Run tool {name:?} with arguments {args}?");
        let approved =
            tokio::task::spawn_blocking(move || Confirm::new(&prompt).with_default(false).prompt())
                .await??;
        Ok(if approved {
            ApprovalDecision::Approve
        } else {
            ApprovalDecision::Deny
        })
    }

    fn tool_status(&mut self, name: &str, state: &'static str) {
        if state == "running" {
            println!("[tool] calling {name}...");
        }
    }
}
