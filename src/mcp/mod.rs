pub mod jsonrpc;
pub mod stdio_client;

use std::collections::{HashMap, HashSet};

use anyhow::{bail, Context, Result};
use serde_json::Value;

use self::stdio_client::McpStdioClient;
use crate::{
    llm::types::ToolDefinition,
    storage::db::{Database, McpServerConfig},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolProfile {
    #[default]
    All,
    ReOnly,
    ChatOnly,
}

impl ToolProfile {
    pub const OPTIONS: [Self; 3] = [Self::All, Self::ReOnly, Self::ChatOnly];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::ReOnly => "RE / Ghidra",
            Self::ChatOnly => "ChatOnly",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::ReOnly => 1,
            Self::ChatOnly => 2,
        }
    }
}

#[derive(Default)]
pub struct McpManager {
    clients: Vec<McpStdioClient>,
    tools: Vec<ToolDefinition>,
    routes: HashMap<String, usize>,
    re_tools: HashSet<String>,
}

impl McpManager {
    pub async fn start(db: &Database) -> Result<Self> {
        Self::start_configs(db.list_mcps()?).await
    }

    pub(crate) async fn start_configs(configs: Vec<McpServerConfig>) -> Result<Self> {
        let mut manager = Self::default();
        for config in configs.into_iter().filter(|config| config.enabled) {
            let mut client = McpStdioClient::spawn(&config)?;
            client
                .initialize()
                .await
                .with_context(|| format!("Initializing MCP server {}", config.name))?;
            let tools = client
                .list_tools()
                .await
                .with_context(|| format!("Listing tools on MCP server {}", config.name))?;
            let index = manager.clients.len();
            for tool in tools {
                manager.register_tool(&config.name, index, tool)?;
            }
            manager.clients.push(client);
        }
        Ok(manager)
    }

    fn register_tool(&mut self, server: &str, index: usize, tool: ToolDefinition) -> Result<()> {
        let name = &tool.function.name;
        if self.routes.contains_key(name) {
            bail!("Duplicate MCP tool name {name} on server {server}");
        }
        self.routes.insert(name.clone(), index);
        if is_re_name(server) || is_re_name(name) {
            self.re_tools.insert(name.clone());
        }
        self.tools.push(tool);
        Ok(())
    }

    pub async fn shutdown(self) -> Result<()> {
        let mut first_error = None;
        for client in self.clients {
            if let Err(error) = client.shutdown().await {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub fn tools(&self) -> &[ToolDefinition] {
        &self.tools
    }

    pub fn tools_for_profile(&self, profile: ToolProfile) -> Vec<ToolDefinition> {
        self.tools
            .iter()
            .filter(|tool| self.allows_tool(profile, &tool.function.name))
            .cloned()
            .collect()
    }

    pub(crate) fn allows_tool(&self, profile: ToolProfile, name: &str) -> bool {
        match profile {
            ToolProfile::All => self.routes.contains_key(name),
            ToolProfile::ReOnly => self.re_tools.contains(name),
            ToolProfile::ChatOnly => false,
        }
    }

    pub async fn execute_tool(&mut self, name: &str, args: Value) -> Result<String> {
        let &index = self
            .routes
            .get(name)
            .with_context(|| format!("Unknown MCP tool {name}"))?;
        self.clients[index].call_tool(name, args).await
    }
}

fn is_re_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let prefix = name
        .split(['_', '-', '.', ':', '/'])
        .next()
        .unwrap_or_default();
    matches!(prefix, "rea" | "re" | "ghidra")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::db::McpServerConfig;
    use serde_json::json;

    #[test]
    fn tools_are_scoped_by_server_and_tool_prefix() -> Result<()> {
        let mut manager = McpManager::default();
        for (server, name) in [
            ("rea", "inspect_listing"),
            ("GHIDRA-local", "inspect_section"),
            ("other", "re_list"),
            ("other", "ghidra_list"),
            ("other", "read_text"),
            ("other", "recall"),
        ] {
            manager.register_tool(
                server,
                0,
                ToolDefinition {
                    r#type: "function".into(),
                    function: crate::llm::types::FunctionDef {
                        name: name.into(),
                        description: None,
                        parameters: json!({}),
                    },
                },
            )?;
        }
        assert_eq!(manager.tools_for_profile(ToolProfile::All).len(), 6);
        let names = manager
            .tools_for_profile(ToolProfile::ReOnly)
            .into_iter()
            .map(|tool| tool.function.name)
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "inspect_listing",
                "inspect_section",
                "re_list",
                "ghidra_list"
            ]
        );
        assert!(manager.tools_for_profile(ToolProfile::ChatOnly).is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn discovers_and_routes_tools_over_stdio() -> Result<()> {
        let fixture = r#"
            IFS= read -r line || exit 1
            case "$line" in *'"method":"initialize"'*) ;; *) exit 1 ;; esac
            printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/message"}'
            printf '%s\n' '{"jsonrpc":"2.0","id":99,"result":{}}'
            printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
            IFS= read -r line || exit 1
            case "$line" in *'"method":"notifications/initialized"'*) ;; *) exit 1 ;; esac
            IFS= read -r line || exit 1
            case "$line" in *'"method":"tools/list"'*) ;; *) exit 1 ;; esac
            printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[],"nextCursor":"page2"}}'
            IFS= read -r line || exit 1
            case "$line" in *'"cursor":"page2"'*) ;; *) exit 1 ;; esac
            printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"tools":[{"name":"sample","description":"Sample tool","inputSchema":{"type":"object"}}]}}'
            IFS= read -r line || exit 1
            case "$line" in *'"method":"tools/call"'*'"name":"sample"'*) ;; *) exit 1 ;; esac
            printf '%s\n' '{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"hello"},{"type":"text","text":"world"}]}}'
        "#;
        let db = Database::open_in_memory()?;
        let mut config = McpServerConfig {
            id: "enabled".into(),
            name: "fixture".into(),
            command: "/bin/sh".into(),
            args: vec!["-c".into(), fixture.into()],
            env: HashMap::new(),
            enabled: true,
        };
        db.insert_mcp(&config)?;
        config.id = "disabled".into();
        config.name = "disabled".into();
        config.command = "/missing-disabled-mcp-executable".into();
        config.enabled = false;
        db.insert_mcp(&config)?;

        let mut manager = McpManager::start(&db).await?;
        assert_eq!(manager.tools().len(), 1);
        assert_eq!(manager.tools()[0].function.name, "sample");
        assert_eq!(
            manager.tools()[0].function.parameters,
            json!({"type": "object"})
        );
        assert_eq!(
            manager.execute_tool("sample", json!({})).await?,
            "hello\nworld"
        );
        assert!(manager.execute_tool("unknown", json!({})).await.is_err());
        Ok(())
    }
}
