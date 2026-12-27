//! Adding empedokles to the MCP clients on this machine.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

const NAME: &str = "empedokles";

/// An MCP client found on this machine.
pub struct Client {
    pub name: &'static str,
    how: How,
}

enum How {
    /// The client's own command line edits its config.
    Cli {
        program: PathBuf,
        add: &'static [&'static str],
    },
    /// A JSON file maps server names to commands under `key`.
    Json { path: PathBuf, key: &'static str },
}

/// The supported clients installed for the user whose folders these are.
pub fn find_clients(home: &Path, config: &Path) -> Vec<Client> {
    let mut found = Vec::new();
    for (name, program, add) in [
        ("Claude Code", "claude", &["mcp", "add", "-s", "user", NAME, "--"][..]),
        ("Codex", "codex", &["mcp", "add", NAME, "--"][..]),
    ] {
        if let Some(program) = find_program(program) {
            found.push(Client { name, how: How::Cli { program, add } });
        }
    }
    for (name, dir, file, key) in [
        ("Claude Desktop", config.join("Claude"), "claude_desktop_config.json", "mcpServers"),
        ("Cursor", home.join(".cursor"), "mcp.json", "mcpServers"),
        ("VS Code", config.join("Code").join("User"), "mcp.json", "servers"),
        ("Gemini CLI", home.join(".gemini"), "settings.json", "mcpServers"),
    ] {
        if dir.is_dir() {
            found.push(Client { name, how: How::Json { path: dir.join(file), key } });
        }
    }
    found
}

impl Client {
    pub fn is_configured(&self) -> bool {
        match &self.how {
            How::Cli { program, .. } => Command::new(program)
                .args(["mcp", "get", NAME])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success()),
            How::Json { path, key } => std::fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .is_some_and(|config| config[*key].get(NAME).is_some()),
        }
    }

    /// Make the client start `server serve`.
    pub fn add(&self, server: &Path) -> Result<()> {
        match &self.how {
            How::Cli { program, add } => {
                let output = Command::new(program)
                    .args(*add)
                    .arg(server)
                    .arg("serve")
                    .stdin(Stdio::null())
                    .output()
                    .with_context(|| format!("could not run {}", program.display()))?;
                if !output.status.success() {
                    bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
                }
                Ok(())
            }
            How::Json { path, key } => add_to_json(path, key, server),
        }
    }
}

/// Add the server to a JSON config, keeping the rest and a `.bak` of the original.
fn add_to_json(path: &Path, key: &str, server: &Path) -> Result<()> {
    let old = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("could not read {}", path.display())),
    };
    let mut config = match old.as_deref().map(str::trim) {
        None | Some("") => json!({}),
        Some(text) => serde_json::from_str(text).with_context(|| {
            format!("{} is not plain JSON, so add empedokles to it by hand", path.display())
        })?,
    };
    config
        .as_object_mut()
        .and_then(|root| root.entry(key).or_insert_with(|| Value::Object(Map::new())).as_object_mut())
        .with_context(|| format!("{} does not have the expected shape", path.display()))?
        .insert(NAME.to_string(), json!({ "command": server, "args": ["serve"] }));

    if let Some(old) = old {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        std::fs::write(&backup, old).context("could not back up the config")?;
    }
    let text = serde_json::to_string_pretty(&config)? + "\n";
    std::fs::write(path, text).with_context(|| format!("could not write {}", path.display()))
}

/// Look a program up on the PATH, including the `.cmd` shims npm makes on Windows.
fn find_program(name: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) { &["exe", "cmd"] } else { &[""] };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| extensions.iter().map(move |ext| dir.join(name).with_extension(ext)))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("empedokles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn adding_keeps_the_rest_of_the_config_and_a_backup() {
        let home = folder("keeps");
        let path = home.join(".cursor").join("mcp.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = r#"{"zeta":1,"mcpServers":{"other":{"command":"x"}},"alpha":2}"#;
        std::fs::write(&path, old).unwrap();

        let clients = find_clients(&home, &home.join("none"));
        let cursor = clients.iter().find(|c| c.name == "Cursor").unwrap();
        assert!(!cursor.is_configured());
        cursor.add(Path::new("/bin/empedokles")).unwrap();
        assert!(cursor.is_configured());

        let text = std::fs::read_to_string(&path).unwrap();
        let config: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(config["mcpServers"]["other"]["command"], "x");
        assert_eq!(config["mcpServers"][NAME]["command"], "/bin/empedokles");
        assert!(text.find("zeta") < text.find("alpha"), "key order changed: {text}");
        assert_eq!(std::fs::read_to_string(home.join(".cursor/mcp.json.bak")).unwrap(), old);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_missing_config_is_created_and_an_unreadable_one_is_left_alone() {
        let dir = folder("creates");
        let path = dir.join("mcp.json");
        add_to_json(&path, "servers", Path::new("/e")).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("servers"));

        for broken in ["{ // a comment\n}", "[]", r#"{"servers": 3}"#] {
            std::fs::write(&path, broken).unwrap();
            assert!(add_to_json(&path, "servers", Path::new("/e")).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
