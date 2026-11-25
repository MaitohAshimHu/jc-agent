use crate::llm::types::Message;

use anyhow::{ensure, Context, Result};
use directories::ProjectDirs;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub alias: String,
    pub provider: String,
    pub base_url: String,
    pub model_id: String,
    pub context_window: i64,
    pub tool_mode: String, // "native" or "prompt"
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub enabled: bool,
}

pub(crate) struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub is_active: bool,
}

pub(crate) struct SavedChat {
    pub id: String,
    pub revision: i64,
    pub messages: Vec<Message>,
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open_default() -> Result<Self> {
        let dirs = ProjectDirs::from("dev", "jc", "jc-agent")
            .context("Could not determine XDG data directory")?;
        let data_dir = dirs.data_dir();
        fs::create_dir_all(data_dir).context("Failed to create data directory")?;
        let db_path: PathBuf = data_dir.join("state.db");
        let conn = Connection::open(db_path).context("Failed to open SQLite database")?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    pub(crate) fn check_integrity(&self) -> Result<()> {
        let status: String = self
            .conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        anyhow::ensure!(status == "ok", "SQLite quick_check failed: {status}");
        Ok(())
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS models (
                id TEXT PRIMARY KEY,
                alias TEXT UNIQUE NOT NULL,
                provider TEXT NOT NULL,
                base_url TEXT NOT NULL,
                model_id TEXT NOT NULL,
                context_window INTEGER NOT NULL DEFAULT 32768,
                tool_mode TEXT NOT NULL DEFAULT 'native',
                is_default INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS mcp_servers (
                id TEXT PRIMARY KEY,
                name TEXT UNIQUE NOT NULL,
                command TEXT NOT NULL,
                args_json TEXT NOT NULL,
                env_json TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS skills (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL,
                system_prompt TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 0
            );
            CREATE UNIQUE INDEX IF NOT EXISTS one_active_skill ON skills(is_active)
                WHERE is_active = 1;
            CREATE TABLE IF NOT EXISTS chat_sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                revision INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chat_messages (
                session_id TEXT NOT NULL REFERENCES chat_sessions(id),
                position INTEGER NOT NULL,
                message_json TEXT NOT NULL,
                PRIMARY KEY (session_id, position)
            );",
        )?;
        Ok(())
    }

    pub(crate) fn list_chats(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, title FROM chat_sessions ORDER BY updated_at DESC, id")?;
        let chats = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(chats.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn load_chat(&self, id: String) -> Result<SavedChat> {
        let tx = self.conn.unchecked_transaction()?;
        let revision = tx
            .query_row(
                "SELECT revision FROM chat_sessions WHERE id = ?1",
                [&id],
                |row| row.get(0),
            )
            .context("Could not load saved chat")?;
        let messages = {
            let mut stmt = tx.prepare(
                "SELECT message_json FROM chat_messages WHERE session_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([&id], |row| row.get::<_, String>(0))?;
            rows.map(|row| Ok(serde_json::from_str(&row?)?))
                .collect::<Result<Vec<_>>>()?
        };
        tx.commit()?;
        Ok(SavedChat {
            id,
            revision,
            messages,
        })
    }

    pub(crate) fn save_chat(&self, id: &str, revision: i64, messages: &[Message]) -> Result<()> {
        let title: String = messages
            .iter()
            .find(|message| message.role == "user")
            .and_then(|message| message.content.as_deref())
            .unwrap_or("Empty chat")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(64)
            .collect();
        let tx = self.conn.unchecked_transaction()?;
        let updated = if revision == 0 {
            tx.execute(
                "INSERT INTO chat_sessions (id, title, revision) VALUES (?1, ?2, 1)",
                params![id, title],
            )?
        } else {
            tx.execute(
                "UPDATE chat_sessions SET title = ?2, updated_at = CURRENT_TIMESTAMP,
                 revision = revision + 1 WHERE id = ?1 AND revision = ?3",
                params![id, title, revision],
            )?
        };
        ensure!(updated == 1, "This chat was updated in another session");
        tx.execute("DELETE FROM chat_messages WHERE session_id = ?1", [id])?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO chat_messages (session_id, position, message_json) VALUES (?1, ?2, ?3)",
            )?;
            for (position, message) in messages.iter().enumerate() {
                insert.execute(params![id, position, serde_json::to_string(message)?])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn save_skill(&self, skill: &Skill) -> Result<()> {
        self.conn.execute(
            "INSERT INTO skills (id, name, description, system_prompt) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name,
                 description = excluded.description, system_prompt = excluded.system_prompt",
            params![skill.id, skill.name, skill.description, skill.system_prompt],
        )?;
        Ok(())
    }

    pub(crate) fn list_skills(&self) -> Result<Vec<Skill>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description, system_prompt, is_active FROM skills ORDER BY name",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Skill {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                system_prompt: row.get(3)?,
                is_active: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn delete_skill(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM skills WHERE id = ?1", [id])?;
        Ok(())
    }

    pub(crate) fn activate_skill(&self, id: Option<&str>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE skills SET is_active = 0 WHERE is_active = 1", [])?;
        if let Some(id) = id {
            let count = tx.execute("UPDATE skills SET is_active = 1 WHERE id = ?1", [id])?;
            anyhow::ensure!(count == 1, "Skill no longer exists");
        }
        tx.commit()?;
        Ok(())
    }

    pub fn insert_model(&self, m: &ModelConfig) -> Result<()> {
        self.conn.execute(
            "INSERT INTO models (id, alias, provider, base_url, model_id, context_window, tool_mode, is_default)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                m.id,
                m.alias,
                m.provider,
                m.base_url,
                m.model_id,
                m.context_window,
                m.tool_mode,
                m.is_default as i32
            ],
        )?;
        Ok(())
    }

    pub fn update_model(&self, m: &ModelConfig) -> Result<()> {
        self.conn.execute(
            "UPDATE models
             SET alias = ?2, provider = ?3, base_url = ?4, model_id = ?5,
                 context_window = ?6, tool_mode = ?7, is_default = ?8
             WHERE id = ?1",
            params![
                m.id,
                m.alias,
                m.provider,
                m.base_url,
                m.model_id,
                m.context_window,
                m.tool_mode,
                m.is_default as i32
            ],
        )?;
        Ok(())
    }

    pub fn delete_model(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM models WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_models(&self) -> Result<Vec<ModelConfig>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, alias, provider, base_url, model_id, context_window, tool_mode, is_default
             FROM models ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ModelConfig {
                id: row.get(0)?,
                alias: row.get(1)?,
                provider: row.get(2)?,
                base_url: row.get(3)?,
                model_id: row.get(4)?,
                context_window: row.get(5)?,
                tool_mode: row.get(6)?,
                is_default: row.get::<_, i32>(7)? != 0,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_model_by_alias(&self, alias: &str) -> Result<Option<ModelConfig>> {
        let models = self.list_models()?;
        Ok(models.into_iter().find(|m| m.alias == alias))
    }

    pub fn set_default_model(&self, alias: &str) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE models SET is_default = (alias = ?1)
             WHERE (is_default != 0 OR alias = ?1)
               AND EXISTS (SELECT 1 FROM models WHERE alias = ?1)",
            [alias],
        )?;
        ensure!(changed > 0, "No saved model with alias {alias:?}");
        Ok(())
    }

    pub fn insert_mcp(&self, s: &McpServerConfig) -> Result<()> {
        let args_json = serde_json::to_string(&s.args)?;
        let env_json = serde_json::to_string(&s.env)?;
        self.conn.execute(
            "INSERT INTO mcp_servers (id, name, command, args_json, env_json, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                s.id,
                s.name,
                s.command,
                args_json,
                env_json,
                s.enabled as i32
            ],
        )?;
        Ok(())
    }

    pub fn delete_mcp(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM mcp_servers WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_mcps(&self) -> Result<Vec<McpServerConfig>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, command, args_json, env_json, enabled FROM mcp_servers ORDER BY name ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut servers = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            let args_json: String = row.get(3)?;
            let env_json: String = row.get(4)?;
            let args = serde_json::from_str(&args_json)
                .with_context(|| format!("Invalid args_json for MCP server {name:?}"))?;
            let env = serde_json::from_str(&env_json)
                .with_context(|| format!("Invalid env_json for MCP server {name:?}"))?;
            servers.push(McpServerConfig {
                id: row.get(0)?,
                name,
                command: row.get(2)?,
                args,
                env,
                enabled: row.get::<_, i32>(5)? != 0,
            });
        }
        Ok(servers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_round_trip_and_stale_writer() -> Result<()> {
        let db = Database::open_in_memory()?;
        let messages: Vec<Message> = serde_json::from_value(serde_json::json!([
            {"role":"user","content":"Inspect fixture"},
            {"role":"assistant","tool_calls":[{"id":"call-1","type":"function","function":{"name":"fixture","arguments":"{}"}}]},
            {"role":"tool","content":"result","tool_call_id":"call-1"},
            {"role":"assistant","content":"Done"}
        ]))?;
        db.save_chat("chat", 0, &messages)?;
        assert_eq!(
            db.list_chats()?,
            vec![("chat".into(), "Inspect fixture".into())]
        );
        let saved = db.load_chat("chat".into())?;
        assert_eq!(saved.revision, 1);
        assert_eq!(
            serde_json::to_value(saved.messages)?,
            serde_json::to_value(&messages)?
        );
        db.save_chat("chat", saved.revision, &[])?;
        assert!(db.save_chat("chat", saved.revision, &messages).is_err());
        assert!(db.load_chat("chat".into())?.messages.is_empty());
        Ok(())
    }

    #[test]
    fn skill_crud_and_activation() -> Result<()> {
        let db = Database::open_in_memory()?;
        let mut skill = Skill {
            id: "first".into(),
            name: "Coding".into(),
            description: "Developer support".into(),
            system_prompt: "Review code".into(),
            is_active: false,
        };
        db.save_skill(&skill)?;
        db.activate_skill(Some(&skill.id))?;
        assert!(db.activate_skill(Some("missing")).is_err());
        skill.system_prompt = "Explain code".into();
        db.save_skill(&skill)?;
        let saved = db.list_skills()?.pop().unwrap();
        assert_eq!(saved.name, skill.name);
        assert_eq!(saved.description, skill.description);
        assert_eq!(saved.system_prompt, skill.system_prompt);
        assert!(saved.is_active);
        db.activate_skill(None)?;
        assert!(!db.list_skills()?[0].is_active);
        db.delete_skill(&skill.id)?;
        assert!(db.list_skills()?.is_empty());
        Ok(())
    }

    #[test]
    fn test_model_crud() -> Result<()> {
        let db = Database::open_in_memory()?;
        let mut model = ModelConfig {
            id: "m1".into(),
            alias: "venice-552b".into(),
            provider: "Venice AI".into(),
            base_url: "https://api.venice.ai/api/v1".into(),
            model_id: "deepseek-v4-1-flash-1017-uncensored".into(),
            context_window: 1_000_000,
            tool_mode: "native".into(),
            is_default: true,
        };
        db.insert_model(&model)?;
        assert_eq!(db.list_models()?.len(), 1);

        model.alias = "venice-main".into();
        model.base_url = "https://updated.example/v1".into();
        db.update_model(&model)?;
        assert!(db.get_model_by_alias("venice-main")?.is_some());
        let saved = db.list_models()?;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].base_url, model.base_url);

        db.delete_model("m1")?;
        assert!(db.list_models()?.is_empty());
        Ok(())
    }

    #[test]
    fn set_default_model_replaces_previous_default() -> Result<()> {
        let db = Database::open_in_memory()?;
        db.conn.execute_batch(
            "INSERT INTO models (id, alias, provider, base_url, model_id, is_default)
             VALUES ('m1', 'first', 'local', 'http://localhost', 'one', 1),
                    ('m2', 'second', 'local', 'http://localhost', 'two', 0);",
        )?;

        db.set_default_model("second")?;
        db.set_default_model("second")?;
        assert!(db.set_default_model("missing").is_err());
        let models = db.list_models()?;
        assert!(!models[0].is_default);
        assert!(models[1].is_default);
        Ok(())
    }

    #[test]
    fn list_mcps_reports_invalid_json() -> Result<()> {
        for (args, env, column) in [("{}", "{}", "args_json"), ("[]", "[]", "env_json")] {
            let db = Database::open_in_memory()?;
            db.conn.execute(
                "INSERT INTO mcp_servers (id, name, command, args_json, env_json)
                 VALUES ('m1', 'fixture', 'fixture', ?1, ?2)",
                [args, env],
            )?;
            let error = db.list_mcps().unwrap_err().to_string();
            assert!(
                error.contains(column) && error.contains("fixture"),
                "{error}"
            );
        }
        Ok(())
    }
}
