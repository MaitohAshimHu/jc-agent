mod agent;
mod cli;
mod llm;
mod mcp;
mod storage;
mod tui;

use clap::Parser;
use cli::{Cli, Command};
use storage::db::Database;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Model { action } => {
            cli::model_wizard::run(&Database::open_default()?, action).await
        }
        Command::Mcp { action } => cli::mcp_wizard::run(&Database::open_default()?, action).await,
        Command::Chat { model, plain: true } => {
            agent::repl::run(&Database::open_default()?, model.as_deref()).await
        }
        Command::Chat {
            model,
            plain: false,
        } => tui::run(model).await,
    }
}
