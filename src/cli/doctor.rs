use std::{
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Result;
use tokio::process::Command;

use crate::storage::{db::Database, secrets};

pub(crate) async fn run() -> Result<()> {
    let database = Database::open_default();
    let sqlite = match &database {
        Ok(db) => report("SQLite", db.check_integrity()),
        Err(error) => {
            println!("SQLite: {error:#}");
            false
        }
    };
    let keyring = report(
        "Secret Service",
        tokio::task::spawn_blocking(secrets::check_backend).await?,
    );
    let mut node = Command::new("node");
    node.arg("--version").kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(3), node.output()).await {
        Ok(Ok(output)) if output.status.success() => {
            println!(
                "Node.js: {}",
                String::from_utf8_lossy(&output.stdout).trim()
            );
        }
        _ => println!("Node.js: version unavailable"),
    }
    print_path(
        "Ghidra",
        env::var_os("GHIDRA_INSTALL_DIR")
            .map(PathBuf::from)
            .or_else(super::mcp_wizard::detect_ghidra),
        Path::is_dir,
    );
    print_path(
        "Java",
        env::var_os("JAVA_HOME")
            .map(|path| PathBuf::from(path).join("bin/java"))
            .or_else(|| find_command("java", env::var_os("PATH").as_deref())),
        executable,
    );
    if let Ok(db) = database {
        let servers = db.list_mcps()?;
        if servers.is_empty() {
            println!("MCP: no configured servers");
        }
        for server in servers {
            let path = server
                .env
                .get("PATH")
                .map(Into::into)
                .or_else(|| env::var_os("PATH"));
            let status = if !server.enabled {
                "disabled"
            } else if find_command(&server.command, path.as_deref()).is_some() {
                "enabled, executable found"
            } else {
                "enabled, executable unavailable"
            };
            println!("MCP {}: {status}", server.name);
            for variable in ["GHIDRA_INSTALL_DIR", "JAVA_HOME"] {
                if let Some(path) = server.env.get(variable) {
                    print_path(variable, Some(path.into()), Path::is_dir);
                }
            }
        }
    }
    anyhow::ensure!(sqlite && keyring, "A storage diagnostic failed");
    Ok(())
}

fn report(label: &str, result: Result<()>) -> bool {
    match result {
        Ok(()) => {
            println!("{label}: OK");
            true
        }
        Err(error) => {
            println!("{label}: {error:#}");
            false
        }
    }
}

fn print_path(label: &str, path: Option<PathBuf>, check: impl FnOnce(&Path) -> bool) {
    match path {
        Some(path) if check(&path) => println!("{label}: {}", path.display()),
        Some(path) => println!("{label}: unavailable at {}", path.display()),
        None => println!("{label}: not found"),
    }
}

fn find_command(command: &str, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if command.contains('/') {
        let path = PathBuf::from(command);
        return executable(&path).then_some(path);
    }
    env::split_paths(path?)
        .map(|dir| dir.join(command))
        .find(|path| executable(path))
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}
