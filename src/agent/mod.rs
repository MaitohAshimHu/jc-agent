pub mod repl;

use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{collections::HashSet, future::Future};

use crate::{
    llm::{
        client::LlmClient,
        types::{Message, ToolCall, ToolDefinition, Usage},
    },
    mcp::{McpManager, ToolProfile},
    storage::{
        db::{Database, ModelConfig, SavedChat},
        secrets,
    },
};

const MAX_TOOL_ROUNDS: usize = 15;

pub(crate) fn select_startup_model(db: &Database, alias: Option<&str>) -> Result<ModelConfig> {
    match alias {
        Some(alias) => db
            .get_model_by_alias(alias)?
            .with_context(|| format!("No saved model with alias {alias:?}")),
        None => {
            let models = db.list_models()?;
            models
                .iter()
                .find(|model| model.is_default)
                .or_else(|| models.first())
                .cloned()
                .context("No saved models. Run jc-agent model add first")
        }
    }
}

pub(crate) fn load_key(model: &ModelConfig) -> Result<String> {
    match secrets::get_api_key(&model.id) {
        Ok(key) => Ok(key),
        Err(error)
            if matches!(
                error.downcast_ref::<keyring::Error>(),
                Some(keyring::Error::NoEntry)
            ) =>
        {
            Ok(String::new())
        }
        Err(error) => {
            Err(error).with_context(|| format!("Could not load key for model {:?}", model.alias))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApprovalDecision {
    Approve,
    Deny,
    AlwaysAllow,
}

pub(crate) trait ToolApprover: Send {
    fn approve(
        &mut self,
        call_id: &str,
        name: &str,
        args: &Value,
    ) -> impl Future<Output = Result<ApprovalDecision>> + Send;

    fn tool_status(&mut self, name: &str, state: &'static str);
}

pub(crate) enum ReplyEvent<'a> {
    Delta(&'a str),
    Finished(&'a str),
    Failover(&'a ModelConfig),
}

pub(crate) fn project_context(start: &std::path::Path) -> Result<Option<String>> {
    let Some(root) = start.ancestors().find(|path| path.join(".git").exists()) else {
        return Ok(None);
    };
    let path = root.join("AGENTS.md");
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("Could not read {}", path.display())),
    }
}

fn request_messages<'a>(
    history: &'a [Message],
    project: Option<&str>,
    skill: Option<&str>,
) -> std::borrow::Cow<'a, [Message]> {
    let parts: Vec<_> = [skill, project]
        .into_iter()
        .flatten()
        .filter(|text| !text.trim().is_empty())
        .collect();
    if parts.is_empty() {
        return history.into();
    }
    let mut messages = Vec::with_capacity(history.len() + 1);
    messages.push(Message {
        role: "system".into(),
        content: Some(parts.join("\n\n")),
        tool_calls: None,
        tool_call_id: None,
    });
    messages.extend_from_slice(history);
    messages.into()
}

pub struct AgentSession {
    active_model: ModelConfig,
    api_key: String,
    history: Vec<Message>,
    saved_chat: Option<(String, i64)>,
    fallback_models: Vec<ModelConfig>,
    pub(crate) project_prompt: Option<String>,
    pub(crate) skill_prompt: Option<String>,
    llm: LlmClient,
    mcp: McpManager,
    always_allow: HashSet<String>,
    usage: Usage,
}

impl AgentSession {
    pub fn new(active_model: ModelConfig, api_key: String, mcp: McpManager) -> Self {
        Self {
            active_model,
            api_key,
            history: Vec::new(),
            saved_chat: None,
            fallback_models: Vec::new(),
            project_prompt: None,
            skill_prompt: None,
            llm: LlmClient::default(),
            mcp,
            always_allow: HashSet::new(),
            usage: Usage::default(),
        }
    }

    pub(crate) fn configure_chat(&mut self, saved: Option<SavedChat>, models: Vec<ModelConfig>) {
        self.fallback_models = models;
        if let Some(saved) = saved {
            self.saved_chat = Some((saved.id, saved.revision));
            self.history = saved.messages;
        } else {
            self.saved_chat = Some((uuid::Uuid::new_v4().to_string(), 0));
        }
    }

    pub(crate) fn history(&self) -> &[Message] {
        &self.history
    }

    fn checkpoint(&mut self) -> Result<()> {
        if let Some((id, revision)) = &mut self.saved_chat {
            Database::open_default()?.save_chat(id, *revision, &self.history)?;
            *revision += 1;
        }
        Ok(())
    }

    pub(crate) async fn send_user_message(
        &mut self,
        input: &str,
        approver: &mut impl ToolApprover,
        profile: impl Fn() -> ToolProfile + Send + Sync,
        mut observer: Option<&mut (dyn FnMut(ReplyEvent<'_>) + Send)>,
    ) -> Result<String> {
        self.history.push(Message {
            role: "user".into(),
            content: Some(input.into()),
            tool_calls: None,
            tool_call_id: None,
        });

        let mut attempted = HashSet::from([self.active_model.id.clone()]);
        for round in 0..=MAX_TOOL_ROUNDS {
            let tools = self.mcp.tools_for_profile(profile());
            let messages = request_messages(
                &self.history,
                self.project_prompt.as_deref(),
                self.skill_prompt.as_deref(),
            );
            let completion = loop {
                let result = match observer.as_mut() {
                    Some(observer) => {
                        self.llm
                            .chat_completion_stream(
                                &self.active_model,
                                &self.api_key,
                                &messages,
                                &tools,
                                &mut |text| observer(ReplyEvent::Delta(text)),
                            )
                            .await
                    }
                    None => {
                        self.llm
                            .chat_completion(&self.active_model, &self.api_key, &messages, &tools)
                            .await
                    }
                };
                if !result.as_ref().is_err_and(retryable_provider_error) {
                    break result;
                }
                let start = self
                    .fallback_models
                    .iter()
                    .position(|model| model.id == self.active_model.id)
                    .map_or(0, |index| index + 1);
                let next = self
                    .fallback_models
                    .iter()
                    .cycle()
                    .skip(start)
                    .take(self.fallback_models.len())
                    .filter(|model| attempted.insert(model.id.clone()))
                    .find_map(|model| load_key(model).ok().map(|key| (model.clone(), key)));
                let Some((model, key)) = next else {
                    break result;
                };
                if let Some(observer) = observer.as_mut() {
                    observer(ReplyEvent::Failover(&model));
                } else {
                    eprintln!("Provider unavailable. Switching to {}.", model.alias);
                }
                self.active_model = model;
                self.api_key = key;
            };
            let (reply, usage) = match completion {
                Ok(reply) => reply,
                Err(error) => {
                    if round == 0 {
                        self.history.pop();
                    }
                    return Err(error);
                }
            };
            if let Some(usage) = usage {
                self.record_usage(usage);
            }
            if let Some(observer) = observer.as_mut() {
                observer(ReplyEvent::Finished(
                    reply.content.as_deref().unwrap_or_default(),
                ));
            }
            let calls = reply.tool_calls.clone().unwrap_or_default();
            if calls.is_empty() {
                let content = reply.content.clone().unwrap_or_default();
                self.history.push(reply);
                self.checkpoint()?;
                return Ok(content);
            }
            ensure!(
                round < MAX_TOOL_ROUNDS,
                "Reached the limit of {MAX_TOOL_ROUNDS} tool-call rounds"
            );

            self.history.push(reply);
            for call in calls {
                let content = if tools
                    .iter()
                    .any(|tool| tool.function.name == call.function.name)
                {
                    match self.run_tool(&call, approver, &profile).await {
                        Ok(result) => result,
                        Err(error) => format!("Tool error: {error:#}"),
                    }
                } else {
                    "Tool call declined because the tool was outside the requested profile.".into()
                };
                self.history.push(Message {
                    role: "tool".into(),
                    content: Some(content),
                    tool_calls: None,
                    tool_call_id: Some(call.id),
                });
            }
            self.checkpoint()?;
        }
        unreachable!("the final round returns either an answer or the tool-call limit")
    }

    async fn run_tool(
        &mut self,
        call: &ToolCall,
        approver: &mut impl ToolApprover,
        profile: &(impl Fn() -> ToolProfile + Sync),
    ) -> Result<String> {
        let name = &call.function.name;
        let args: Value = serde_json::from_str(&call.function.arguments)
            .context("Invalid JSON in tool arguments")?;
        ensure!(args.is_object(), "Tool arguments must be a JSON object");

        if !self.mcp.allows_tool(profile(), name) {
            return Ok("Tool call declined because the tool is outside the active profile.".into());
        }
        let decision = self.approval_for(approver, &call.id, name, &args).await?;
        if decision == ApprovalDecision::Deny {
            approver.tool_status(name, "declined");
            return Ok("Tool call declined by the user.".into());
        }
        if !self.mcp.allows_tool(profile(), name) {
            return Ok("Tool call declined because the tool is outside the active profile.".into());
        }

        approver.tool_status(name, "running");
        let result = self.mcp.execute_tool(name, args).await;
        approver.tool_status(
            name,
            if result.is_ok() {
                "completed"
            } else {
                "failed"
            },
        );
        result
    }

    async fn approval_for(
        &mut self,
        approver: &mut impl ToolApprover,
        call_id: &str,
        name: &str,
        args: &Value,
    ) -> Result<ApprovalDecision> {
        if self.always_allow.contains(name) {
            return Ok(ApprovalDecision::Approve);
        }
        let decision = approver.approve(call_id, name, args).await?;
        if decision == ApprovalDecision::AlwaysAllow {
            self.always_allow.insert(name.into());
        }
        Ok(decision)
    }

    pub(crate) fn tool_counts(&self) -> [usize; 3] {
        ToolProfile::OPTIONS.map(|profile| self.mcp.tools_for_profile(profile).len())
    }

    fn record_usage(&mut self, usage: Usage) {
        self.usage.prompt_tokens = self.usage.prompt_tokens.saturating_add(usage.prompt_tokens);
        self.usage.completion_tokens = self
            .usage
            .completion_tokens
            .saturating_add(usage.completion_tokens);
        self.usage.total_tokens = self.usage.total_tokens.saturating_add(usage.total_tokens);
    }

    pub(crate) fn usage(&self) -> Usage {
        self.usage
    }

    pub fn switch_model(&mut self, new_model: ModelConfig, new_key: String) {
        self.active_model = new_model;
        self.api_key = new_key;
    }

    pub fn active_model(&self) -> &ModelConfig {
        &self.active_model
    }

    pub fn tools(&self) -> &[ToolDefinition] {
        self.mcp.tools()
    }

    pub fn clear_history(&mut self) -> Result<()> {
        let history = std::mem::take(&mut self.history);
        if let Err(error) = self.checkpoint() {
            self.history = history;
            return Err(error);
        }
        Ok(())
    }

    pub async fn shutdown(self) -> Result<()> {
        self.mcp.shutdown().await
    }
}

fn retryable_provider_error(error: &anyhow::Error) -> bool {
    error.downcast_ref::<reqwest::Error>().is_some_and(|error| {
        error.is_timeout()
            || error
                .status()
                .is_some_and(|status| status.as_u16() == 429 || status.is_server_error())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn system_prompt_changes_without_mutating_history() {
        let history = vec![Message {
            role: "user".into(),
            content: Some("Hello".into()),
            tool_calls: None,
            tool_call_id: None,
        }];
        let request = request_messages(&history, Some("Project"), Some("Skill"));
        assert_eq!(request[0].role, "system");
        assert_eq!(request[0].content.as_deref(), Some("Skill\n\nProject"));
        assert_eq!(request[1].content.as_deref(), Some("Hello"));
        assert_eq!(
            request_messages(&history, Some("Project"), None)[0]
                .content
                .as_deref(),
            Some("Project")
        );
        assert_eq!(request_messages(&history, None, None).len(), 1);
        assert_eq!(history[0].role, "user");
    }

    #[derive(Default)]
    struct Approver {
        requests: Vec<String>,
    }

    impl ToolApprover for Approver {
        async fn approve(
            &mut self,
            id: &str,
            name: &str,
            _args: &Value,
        ) -> Result<ApprovalDecision> {
            self.requests.push(id.into());
            Ok(if name == "fixture" {
                ApprovalDecision::AlwaysAllow
            } else {
                ApprovalDecision::Deny
            })
        }

        fn tool_status(&mut self, _name: &str, _state: &'static str) {}
    }

    #[tokio::test]
    async fn rate_limit_retries_with_secondary_model() -> Result<()> {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base_url = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move {
            for (model, status, body) in [
                ("primary", "429 Too Many Requests", "{}"),
                (
                    "secondary",
                    "200 OK",
                    r#"{"choices":[{"message":{"role":"assistant","content":"Recovered"}}]}"#,
                ),
            ] {
                let (socket, _) = listener.accept().await?;
                let mut socket = BufReader::new(socket);
                let mut length = None;
                loop {
                    let mut header = String::new();
                    let read = socket.read_line(&mut header).await?;
                    ensure!(read > 0, "Unexpected request EOF");
                    if header == "\r\n" {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        length = Some(value.trim().parse::<usize>()?);
                    }
                }
                let mut request = vec![0; length.context("Missing content length")?];
                socket.read_exact(&mut request).await?;
                let request: Value = serde_json::from_slice(&request)?;
                assert_eq!(request["model"], model);
                assert_eq!(
                    request["messages"],
                    json!([
                        {"role":"assistant","content":"Previous reply"},
                        {"role":"user","content":"Hello"}
                    ])
                );
                socket.write_all(format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ).as_bytes()).await?;
            }
            Ok::<_, anyhow::Error>(())
        });

        keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
        let model = |name: &str| ModelConfig {
            id: name.into(),
            alias: name.into(),
            provider: "mock".into(),
            base_url: base_url.clone(),
            model_id: name.into(),
            context_window: 4096,
            tool_mode: "native".into(),
            is_default: false,
        };
        let mut session = AgentSession::new(model("primary"), String::new(), McpManager::default());
        session.fallback_models = vec![model("primary"), model("secondary")];
        session.history =
            serde_json::from_value(json!([{"role":"assistant","content":"Previous reply"}]))?;
        let mut approver = Approver::default();
        let mut switched = None;
        let mut observe = |event: ReplyEvent<'_>| {
            if let ReplyEvent::Failover(model) = event {
                switched = Some(model.alias.clone());
            }
        };
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            session.send_user_message(
                "Hello",
                &mut approver,
                || ToolProfile::ChatOnly,
                Some(&mut observe),
            ),
        )
        .await??;
        assert_eq!(result, "Recovered");
        assert_eq!(session.active_model().alias, "secondary");
        assert_eq!(switched.as_deref(), Some("secondary"));
        assert_eq!(session.history().len(), 3);
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn always_allow_is_cached_by_tool_for_the_session() -> Result<()> {
        let model = ModelConfig {
            id: "mock".into(),
            alias: "mock".into(),
            provider: "local".into(),
            base_url: String::new(),
            model_id: "mock".into(),
            context_window: 4096,
            tool_mode: "native".into(),
            is_default: false,
        };
        let mut session = AgentSession::new(model.clone(), String::new(), McpManager::default());
        let mut approver = Approver::default();

        assert_eq!(
            session
                .approval_for(&mut approver, "1", "fixture", &json!({}))
                .await?,
            ApprovalDecision::AlwaysAllow
        );
        session.clear_history()?;
        assert_eq!(
            session
                .approval_for(&mut approver, "2", "fixture", &json!({"other": true}))
                .await?,
            ApprovalDecision::Approve
        );
        for id in ["3", "4"] {
            assert_eq!(
                session
                    .approval_for(&mut approver, id, "other", &json!({}))
                    .await?,
                ApprovalDecision::Deny
            );
        }
        let mut new_session = AgentSession::new(model, String::new(), McpManager::default());
        assert_eq!(
            new_session
                .approval_for(&mut approver, "5", "fixture", &json!({}))
                .await?,
            ApprovalDecision::AlwaysAllow
        );
        assert_eq!(approver.requests, ["1", "3", "4", "5"]);
        Ok(())
    }
}
