mod agent;
mod cli;
mod llm;
mod mcp;
mod storage;
mod tui;

use std::io::{self, IsTerminal};

use clap::{CommandFactory, Parser};
use cli::{Cli, Command};
use storage::db::Database;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = match Cli::parse().command {
        Some(command) => command,
        None if io::stdin().is_terminal() && io::stdout().is_terminal() => Command::Chat {
            model: None,
            plain: false,
            no_project_context: false,
            resume: None,
        },
        None => {
            Cli::command().print_help()?;
            return Ok(());
        }
    };
    match command {
        Command::Doctor => cli::doctor::run().await,
        Command::Model { action } => {
            cli::model_wizard::run(&Database::open_default()?, action).await
        }
        Command::Mcp { action } => cli::mcp_wizard::run(&Database::open_default()?, action).await,
        Command::Skill { action } => cli::skill_wizard::run(&Database::open_default()?, action),
        Command::Chat {
            model,
            plain,
            no_project_context,
            resume,
        } => {
            let project = if no_project_context {
                None
            } else {
                agent::project_context(&std::env::current_dir()?)?
            };
            let db = Database::open_default()?;
            let saved = resume
                .map(|id| {
                    if !id.is_empty() {
                        return db.load_chat(id);
                    }
                    let chats = db.list_chats()?;
                    anyhow::ensure!(!chats.is_empty(), "No saved chats");
                    let labels = chats
                        .iter()
                        .map(|(id, title)| format!("{title} ({id})"))
                        .collect();
                    let index = inquire::Select::new("Resume chat", labels)
                        .raw_prompt()?
                        .index;
                    db.load_chat(chats[index].0.clone())
                })
                .transpose()?;
            if plain {
                agent::repl::run(&db, model.as_deref(), project, saved).await
            } else {
                tui::run(model, project, saved).await
            }
        }
    }
}
