use anyhow::{Context, Result};
use keyring::Entry;

const SERVICE_NAME: &str = "jc-agent";

pub fn save_api_key(model_id: &str, api_key: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    entry
        .set_password(api_key)
        .context("Failed to save API key to keyring")?;
    Ok(())
}

pub fn get_api_key(model_id: &str) -> Result<String> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    entry
        .get_password()
        .context("Failed to retrieve API key from keyring")
}

pub fn delete_api_key(model_id: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error).context("Failed to delete API key from keyring"),
    }
}
