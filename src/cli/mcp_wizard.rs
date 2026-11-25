use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::Result;
use inquire::{Confirm, Select, Text};
use uuid::Uuid;

use super::{required_text, McpAction};
use crate::storage::db::{Database, McpServerConfig};

pub(crate) async fn run(db: &Database, action: McpAction) -> Result<()> {
    match action {
        McpAction::Add => add(db),
        McpAction::Remove => remove(db),
        McpAction::List => list(db),
        McpAction::Test { name } => test_server(db, &name).await,
    }
}

fn add(db: &Database) -> Result<()> {
    let preset = Select::new(
        "MCP preset",
        vec![
            "REA (Reverse Engineering Agents + Ghidra)",
            "Custom stdio MCP Server",
        ],
    )
    .raw_prompt()?;
    let server = if preset.index == 0 {
        rea_config()?
    } else {
        custom_config()?
    };
    db.insert_mcp(&server)?;
    println!("Added MCP server {}.", server.name);
    Ok(())
}

fn rea_config() -> Result<McpServerConfig> {
    let ghidra = detect_ghidra();
    let ghidra = required_text(
        "GHIDRA_INSTALL_DIR",
        ghidra.as_deref().and_then(Path::to_str),
    )?;
    let java = "/usr/lib/jvm/java-21-openjdk";
    let java = if Path::new(java).is_dir() {
        java.to_owned()
    } else {
        required_text("JAVA_HOME", None)?
    };
    Ok(McpServerConfig {
        id: Uuid::new_v4().to_string(),
        name: "rea".into(),
        command: "npx".into(),
        args: vec!["-y".into(), "rea-agents".into(), "mcp".into()],
        env: HashMap::from([
            ("REA_MCP_INPUT_SCHEMA_PROFILE".into(), "compact".into()),
            ("GHIDRA_INSTALL_DIR".into(), ghidra),
            ("JAVA_HOME".into(), java),
        ]),
        enabled: true,
    })
}

pub(super) fn detect_ghidra() -> Option<PathBuf> {
    fs::read_dir("/opt")
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("ghidra"))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .min()
}

fn custom_config() -> Result<McpServerConfig> {
    let name = required_text("Server name", None)?;
    let command = required_text("Executable", None)?;
    let mut args = Vec::new();
    loop {
        let arg = Text::new("Argument")
            .with_help_message("Enter one argument at a time. Leave blank when finished.")
            .prompt()?;
        if arg.is_empty() {
            break;
        }
        args.push(arg);
    }
    Ok(McpServerConfig {
        id: Uuid::new_v4().to_string(),
        name,
        command,
        args,
        env: HashMap::new(),
        enabled: true,
    })
}

fn remove(db: &Database) -> Result<()> {
    let servers = db.list_mcps()?;
    if servers.is_empty() {
        println!("No saved MCP servers.");
        return Ok(());
    }
    let names = servers.iter().map(|server| server.name.as_str()).collect();
    let selection = Select::new("MCP server", names).raw_prompt()?;
    let server = &servers[selection.index];
    if Confirm::new(&format!("Remove MCP server {}?", server.name))
        .with_default(false)
        .prompt()?
    {
        db.delete_mcp(&server.id)?;
        println!("Removed MCP server {}.", server.name);
    }
    Ok(())
}

fn list(db: &Database) -> Result<()> {
    let servers = db.list_mcps()?;
    if servers.is_empty() {
        println!("No saved MCP servers.");
        return Ok(());
    }
    println!("{:<20} {:<8} COMMAND", "NAME", "ENABLED");
    for server in servers {
        println!(
            "{:<20} {:<8} {}",
            server.name,
            if server.enabled { "yes" } else { "no" },
            server.command
        );
    }
    Ok(())
}

async fn test_server(db: &Database, name: &str) -> Result<()> {
    let config = db
        .list_mcps()?
        .into_iter()
        .find(|config| config.name == name && config.enabled)
        .ok_or_else(|| anyhow::anyhow!("No enabled MCP server named {name}"))?;
    let mut client = crate::mcp::stdio_client::McpStdioClient::spawn(&config)?;
    client.initialize().await?;
    let count = client.list_tools().await?.len();
    println!("{name}: discovered {count} MCP tools.");
    anyhow::ensure!(count > 0, "MCP server {name} exposed no tools");
    Ok(())
}
