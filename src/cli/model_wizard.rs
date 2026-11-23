use anyhow::{Context, Result};
use inquire::{Confirm, CustomType, Password, Select};
use uuid::Uuid;

use super::{required_text, ModelAction};
use crate::llm::{client::LlmClient, PROVIDER_PRESETS};
use crate::storage::{
    db::{Database, ModelConfig},
    secrets,
};

pub(crate) async fn run(db: &Database, action: ModelAction) -> Result<()> {
    match action {
        ModelAction::Add => add(db).await,
        ModelAction::Edit => edit(db),
        ModelAction::Delete => delete(db),
        ModelAction::List => list(db),
        ModelAction::SetDefault { alias } => {
            db.set_default_model(&alias)?;
            println!("Default model set to {alias}.");
            Ok(())
        }
    }
}

async fn add(db: &Database) -> Result<()> {
    let names = PROVIDER_PRESETS.iter().map(|preset| preset.name).collect();
    let selection = Select::new("Provider", names).raw_prompt()?;
    let preset = &PROVIDER_PRESETS[selection.index];
    let base_url = match preset.base_url {
        Some(url) => url.to_owned(),
        None => required_text("Base URL", None)?,
    };
    let api_key = prompt_api_key()?;
    let ids = LlmClient::fetch_available_models(&base_url, &api_key).await?;
    let model_id = if ids.is_empty() {
        required_text("Model ID", None)?
    } else {
        let mut options: Vec<_> = ids.iter().map(String::as_str).collect();
        options.push("Enter manually");
        let selection = Select::new("Model ID", options).raw_prompt()?;
        match ids.get(selection.index) {
            Some(id) => id.clone(),
            None => required_text("Model ID", None)?,
        }
    };
    let model = ModelConfig {
        id: Uuid::new_v4().to_string(),
        alias: required_text("Short alias", None)?,
        provider: preset.name.to_owned(),
        base_url,
        model_id,
        context_window: 32768,
        tool_mode: "native".into(),
        is_default: false,
    };
    db.insert_model(&model)?;
    if !api_key.is_empty() {
        if let Err(error) = secrets::save_api_key(&model.id, &api_key) {
            db.delete_model(&model.id).with_context(|| {
                format!("Could not roll back model after keyring error: {error:#}")
            })?;
            return Err(error);
        }
    }
    println!("Added model {}.", model.alias);
    Ok(())
}

fn edit(db: &Database) -> Result<()> {
    let Some(original) = select_model(db)? else {
        return Ok(());
    };
    let mut model = original.clone();
    let mut api_key = None;
    loop {
        let options = vec![
            format!("1. Alias ({})", model.alias),
            format!("2. Base URL ({})", model.base_url),
            format!("3. Model ID ({})", model.model_id),
            "4. API Key (********)".into(),
            format!("5. Context Window ({})", model.context_window),
            format!("6. Tool Mode ({})", model.tool_mode),
            "7. Save & Exit".into(),
        ];
        match Select::new("Field to edit", options).raw_prompt()?.index {
            0 => model.alias = required_text("Alias", Some(&model.alias))?,
            1 => model.base_url = required_text("Base URL", Some(&model.base_url))?,
            2 => model.model_id = required_text("Model ID", Some(&model.model_id))?,
            3 => api_key = Some(prompt_api_key()?),
            4 => {
                model.context_window = CustomType::<i64>::new("Context window")
                    .with_default(model.context_window)
                    .with_validator(|value: &i64| {
                        Ok(if *value > 0 {
                            inquire::validator::Validation::Valid
                        } else {
                            inquire::validator::Validation::Invalid(
                                "Enter a positive integer.".into(),
                            )
                        })
                    })
                    .prompt()?;
            }
            5 => {
                model.tool_mode = Select::new("Tool mode", vec!["native", "prompt"])
                    .with_starting_cursor(usize::from(model.tool_mode == "prompt"))
                    .prompt()?
                    .to_owned()
            }
            _ => break,
        }
    }
    db.update_model(&model)?;
    if let Some(api_key) = api_key {
        let result = if api_key.is_empty() {
            secrets::delete_api_key(&model.id)
        } else {
            secrets::save_api_key(&model.id, &api_key)
        };
        if let Err(error) = result {
            db.update_model(&original).with_context(|| {
                format!("Could not restore model after keyring error: {error:#}")
            })?;
            return Err(error);
        }
    }
    println!("Saved model {}.", model.alias);
    Ok(())
}

fn delete(db: &Database) -> Result<()> {
    if let Some(model) = select_model(db)? {
        if Confirm::new(&format!("Delete model {}?", model.alias))
            .with_default(false)
            .prompt()?
        {
            secrets::delete_api_key(&model.id)?;
            db.delete_model(&model.id)?;
            println!("Deleted model {}.", model.alias);
        }
    }
    Ok(())
}

fn select_model(db: &Database) -> Result<Option<ModelConfig>> {
    let mut models = db.list_models()?;
    if models.is_empty() {
        println!("No saved models.");
        return Ok(None);
    }
    let aliases = models.iter().map(|model| model.alias.as_str()).collect();
    let index = Select::new("Model", aliases).raw_prompt()?.index;
    Ok(Some(models.swap_remove(index)))
}

fn list(db: &Database) -> Result<()> {
    let models = db.list_models()?;
    if models.is_empty() {
        println!("No saved models.");
        return Ok(());
    }
    println!(
        "{:<20} {:<26} {:<32} DEFAULT",
        "ALIAS", "PROVIDER", "MODEL ID"
    );
    for model in models {
        println!(
            "{:<20} {:<26} {:<32} {}",
            model.alias,
            model.provider,
            model.model_id,
            if model.is_default { "yes" } else { "no" }
        );
    }
    Ok(())
}

fn prompt_api_key() -> Result<String> {
    Ok(Password::new("API key")
        .without_confirmation()
        .with_help_message("Leave blank for an endpoint that needs no key.")
        .prompt()?)
}
