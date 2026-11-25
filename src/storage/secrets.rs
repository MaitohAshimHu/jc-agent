use anyhow::{Context, Result};
use keyring::Entry;

const SERVICE_NAME: &str = "jc-agent";
const BACKEND_HINT: &str =
    "Use a desktop session with an unlocked persistent Secret Service collection";

pub(crate) fn check_backend() -> Result<()> {
    let id = format!("doctor-{}", uuid::Uuid::new_v4());
    let value = "jc-agent diagnostic";
    save_api_key(&id, value)?;
    let readback = get_api_key(&id);
    delete_api_key(&id)?;
    anyhow::ensure!(
        readback? == value,
        "Secret Service diagnostic readback differed"
    );
    Ok(())
}

pub fn save_api_key(model_id: &str, api_key: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    entry
        .set_password(api_key)
        .with_context(|| format!("Failed to save API key. {BACKEND_HINT}"))?;
    Ok(())
}

pub fn get_api_key(model_id: &str) -> Result<String> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    entry
        .get_password()
        .with_context(|| format!("Failed to retrieve API key. {BACKEND_HINT}"))
}

pub fn delete_api_key(model_id: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, model_id).context("Failed to initialize keyring entry")?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => {
            Err(error).with_context(|| format!("Failed to delete API key. {BACKEND_HINT}"))
        }
    }
}
