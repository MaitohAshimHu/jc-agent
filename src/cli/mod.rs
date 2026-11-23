pub mod mcp_wizard;
pub mod model_wizard;

use clap::{Parser, Subcommand};
use inquire::validator::Validation;
use inquire::{InquireError, Text};

#[derive(Parser)]
#[command(version, about)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    Model {
        #[command(subcommand)]
        action: ModelAction,
    },
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },
    Chat {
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
