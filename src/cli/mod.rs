pub mod doctor;
pub mod mcp_wizard;
pub mod model_wizard;
pub mod skill_wizard;

use clap::{Parser, Subcommand};
use inquire::validator::Validation;
use inquire::{InquireError, Text};

#[derive(Parser)]
#[command(version, about)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Check local storage, credential storage, and tool prerequisites.
    Doctor,
    Model {
        #[command(subcommand)]
        action: ModelAction,
    },
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },
    Chat {
        /// Skip repository AGENTS.md context.
        #[arg(long)]
        no_project_context: bool,
        /// Pick a saved chat, or resume a specific session ID.
        #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "", value_name = "ID")]
        resume: Option<String>,
        /// Use the plain terminal REPL.
        #[arg(long)]
        plain: bool,
        #[arg(long, value_name = "ALIAS")]
        model: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ModelAction {
    Add,
    Edit,
    Delete,
    List,
    /// Choose the model used when chat starts without --model.
    SetDefault {
        alias: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum McpAction {
    Add,
    Remove,
    List,
    /// Initialize one enabled server and count its tools.
    Test {
        #[arg(default_value = "rea")]
        name: String,
    },
}

fn required_text(label: &str, initial: Option<&str>) -> Result<String, InquireError> {
    let mut prompt = Text::new(label).with_validator(|value: &str| {
        Ok(if value.trim().is_empty() {
            Validation::Invalid("Enter a value.".into())
        } else {
            Validation::Valid
        })
    });
    if let Some(value) = initial {
        prompt = prompt.with_initial_value(value);
    }
    Ok(prompt.prompt()?.trim().to_owned())
}

#[derive(Subcommand)]
pub(crate) enum SkillAction {
    Add,
    Edit,
    Delete,
    List,
    /// Choose the default skill for new chats.
    Activate,
}
