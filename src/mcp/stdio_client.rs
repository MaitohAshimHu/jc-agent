use std::{
    collections::HashSet,
    process::Stdio,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

use super::jsonrpc::{JsonRpcNotification, JsonRpcRequest, JsonRpcResponse, JSONRPC_VERSION};
use crate::{
    llm::types::{FunctionDef, ToolDefinition},
    storage::db::McpServerConfig,
};

const PROTOCOL_VERSION: &str = "2024-11-05";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

pub struct McpStdioClient {
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    child: Child,
    next_id: AtomicU64,
    write_in_progress: bool,
}

impl McpStdioClient {
    pub fn spawn(cfg: &McpServerConfig) -> Result<Self> {
        let mut child = Command::new(&cfg.command)
            .args(&cfg.args)
            .envs(&cfg.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Could not spawn MCP server {}", cfg.name))?;
        Ok(Self {
            stdin: child.stdin.take().context("Missing MCP stdin")?,
            stdout: BufReader::new(child.stdout.take().context("Missing MCP stdout")?).lines(),
            child,
            next_id: AtomicU64::new(1),
            write_in_progress: false,
        })
    }

    pub async fn shutdown(self) -> Result<()> {
        let Self {
            stdin, mut child, ..
        } = self;
        drop(stdin);
        match timeout(Duration::from_secs(1), child.wait()).await {
            Ok(status) => {
                status.context("Could not reap MCP server")?;
            }
            Err(_) => child.kill().await.context("Could not stop MCP server")?,
        }
        Ok(())
    }

    pub async fn send_request(&mut self, method: &str, params: Value) -> Result<Value> {
        let request = JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION,
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            method: method.to_owned(),
            params,
        };
        timeout(REQUEST_TIMEOUT, async {
            self.write_message(&request).await?;
            self.read_response(request.id).await
        })
        .await
        .with_context(|| format!("Timed out waiting for MCP {method}"))?
        .with_context(|| format!("MCP {method} failed"))
    }

    async fn write_message(&mut self, message: &impl Serialize) -> Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        // A canceled or failed write may leave a partial JSON line on the wire.
        ensure!(
            !self.write_in_progress,
            "Previous MCP message write was interrupted"
        );
        self.write_in_progress = true;
        self.stdin.write_all(&line).await?;
        self.stdin.flush().await?;
        self.write_in_progress = false;
        Ok(())
    }

    async fn read_response(&mut self, id: u64) -> Result<Value> {
        while let Some(line) = self.stdout.next_line().await? {
            let message: Value =
                serde_json::from_str(&line).context("Invalid JSON on MCP stdout")?;
            if message.get("method").is_some()
                || message.get("id").and_then(Value::as_u64) != Some(id)
            {
                continue;
            }
            let response: JsonRpcResponse = serde_json::from_value(message)?;
            ensure!(
                response.jsonrpc == JSONRPC_VERSION && response.id == Some(id),
                "Invalid MCP response envelope"
            );
            if let Some(error) = response.error {
                bail!("JSON-RPC error: {error}");
            }
            return response.result.context("Missing MCP response result");
        }
        bail!("MCP server closed stdout before replying")
    }

    pub async fn initialize(&mut self) -> Result<()> {
        let result = self
            .send_request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {"name": "jc-agent", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        ensure!(
            result["protocolVersion"].as_str() == Some(PROTOCOL_VERSION),
            "Unsupported MCP protocol version: {}",
            result["protocolVersion"]
        );
        timeout(
            REQUEST_TIMEOUT,
            self.write_message(&JsonRpcNotification {
                jsonrpc: JSONRPC_VERSION,
                method: "notifications/initialized",
            }),
        )
        .await
        .context("Timed out sending MCP initialized notification")?
    }

    pub async fn list_tools(&mut self) -> Result<Vec<ToolDefinition>> {
        let mut tools = Vec::new();
        let mut cursors = HashSet::new();
        let mut params = json!({});
        loop {
            let result = self.send_request("tools/list", params).await?;
            let page: ToolPage = serde_json::from_value(result).context("Invalid MCP tool list")?;
            tools.extend(page.tools.into_iter().map(|tool| ToolDefinition {
                r#type: "function".into(),
                function: FunctionDef {
                    name: tool.name,
                    description: tool.description,
                    parameters: tool.input_schema,
                },
            }));
            let Some(cursor) = page.next_cursor else {
                return Ok(tools);
            };
            ensure!(
                cursors.insert(cursor.clone()),
                "Repeated MCP tool list cursor"
            );
            params = json!({"cursor": cursor});
        }
    }

    pub async fn call_tool(&mut self, name: &str, arguments: Value) -> Result<String> {
        let result = self
            .send_request("tools/call", json!({"name": name, "arguments": arguments}))
            .await?;
        let content = result["content"]
            .as_array()
            .context("Missing MCP tool content")?;
        let text = content
            .iter()
            .filter(|item| item["type"].as_str() == Some("text"))
            .filter_map(|item| item["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        ensure!(
            result["isError"].as_bool() != Some(true),
            "MCP tool {name} failed: {text}"
        );
        Ok(text)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolPage {
    tools: Vec<McpTool>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpTool {
    name: String,
    description: Option<String>,
    input_schema: Value,
}
