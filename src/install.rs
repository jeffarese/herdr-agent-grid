use crate::client::{Result, herdr_bin};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use toml_edit::{DocumentMut, Item, value};
const ACTION: &str = "herdr-agent-grid.open";
const LEGACY: &str = "herdr-grid.open";
const KEYS: [&str; 3] = ["cmd+g", "prefix+a", "ctrl+alt+g"];
pub fn config_with_shortcut(text: &str) -> Result<(String, Option<String>)> {
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("Invalid Herdr config: {e}"))?;
    let mut already = false;
    let mut taken = std::collections::HashSet::new();
    if let Some(keys) = doc.get_mut("keys").and_then(Item::as_table_like_mut) {
        for (name, item) in keys.iter_mut() {
            if name == "command" {
                if let Some(commands) = item.as_array_of_tables_mut() {
                    for t in commands.iter_mut() {
                        if t.get("type").and_then(Item::as_str) == Some("plugin_action") {
                            if t.get("command").and_then(Item::as_str) == Some(LEGACY) {
                                let decor = t["command"].as_value().unwrap().decor().clone();
                                t["command"] = value(ACTION);
                                *t["command"].as_value_mut().unwrap().decor_mut() = decor;
                            }
                            if t.get("command").and_then(Item::as_str) == Some(ACTION) {
                                already = true;
                            }
                        }
                        if let Some(key) = t.get("key") {
                            if let Some(s) = key.as_str() {
                                taken.insert(s.to_owned());
                            }
                            if let Some(list) = key.as_array() {
                                for s in list.iter().filter_map(toml_edit::Value::as_str) {
                                    taken.insert(s.to_owned());
                                }
                            }
                        }
                    }
                } else {
                    return Err("Unsupported keys.command format".into());
                }
            } else if let Some(key) = item.as_str() {
                taken.insert(key.to_owned());
            }
        }
    }
    if already {
        return Ok((doc.to_string(), None));
    }
    for key in KEYS {
        if taken.contains(key) {
            return Err(format!("Shortcut {key} is already bound"));
        }
    }
    let result = format!(
        "{}\n\n# Agent Grid: full-panel agent status cards\n[[keys.command]]\nkey = [\"cmd+g\", \"prefix+a\", \"ctrl+alt+g\"]\ntype = \"plugin_action\"\ncommand = \"herdr-agent-grid.open\"\ndescription = \"agent grid\"\n",
        text.trim_end()
    );
    result.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    Ok((result, Some("Cmd+G, prefix then A, or Ctrl+Alt+G".into())))
}
/// Whether a Claude Code hook command runs this grid's `claude-hook`.
fn is_grid_hook(command: &str) -> bool {
    command.contains("herdr-agent-grid") && command.trim_end().ends_with(" claude-hook")
}

/// The hook command for an executable: single quotes for POSIX shells, double
/// quotes on Windows.
pub fn hook_command(exe: &Path) -> String {
    let exe = exe.display().to_string();
    if cfg!(windows) {
        format!("\"{exe}\" claude-hook")
    } else {
        format!("'{}' claude-hook", exe.replace('\'', r"'\''"))
    }
}

/// Claude Code settings with a SessionStart hook that runs `command`, or
/// `None` when they have it already. A grid hook with another path is updated
/// in place; every other setting keeps its value and order.
pub fn settings_with_hook(text: &str, command: &str) -> Result<Option<String>> {
    let mut doc: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(text).map_err(|e| format!("Invalid Claude settings: {e}"))?
    };
    let start = doc
        .as_object_mut()
        .ok_or("Claude settings are not a JSON object")?
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("Unsupported Claude hooks format")?
        .entry("SessionStart")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("Unsupported SessionStart hooks format")?;
    let (mut found, mut changed) = (false, false);
    for hook in start
        .iter_mut()
        .filter_map(|group| group.get_mut("hooks").and_then(Value::as_array_mut))
        .flatten()
    {
        if hook
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(is_grid_hook)
        {
            found = true;
            if hook["command"] != command {
                hook["command"] = command.into();
                changed = true;
            }
        }
    }
    if !found {
        start.push(json!({"hooks": [{"type": "command", "command": command, "timeout": 10}]}));
        changed = true;
    }
    Ok(changed.then(|| serde_json::to_string_pretty(&doc).unwrap() + "\n"))
}

/// Adds the `claude-hook` SessionStart hook to the settings of each Claude
/// Code config folder (`CLAUDE_CONFIG_DIR`, or `~/.claude`, when none is
/// given), so `claude` runs started from Codex become its subagent cards.
pub fn claude_hook(dirs: &[PathBuf]) -> Result<()> {
    let exe = env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| e.to_string())?;
    let command = hook_command(&crate::platform::simplify(exe));
    let default = [env::var("CLAUDE_CONFIG_DIR")
        .ok()
        .filter(|d| !d.is_empty())
        .map(|d| crate::sessions::expand(&d))
        .unwrap_or_else(|| crate::platform::home().join(".claude"))];
    for dir in if dirs.is_empty() { &default[..] } else { dirs } {
        let mut path = dir.join("settings.json");
        // Follow an existing dotfiles symlink to preserve its target.
        if fs::symlink_metadata(&path).is_ok() {
            path = crate::platform::simplify(path.canonicalize().map_err(|e| e.to_string())?);
        }
        let old = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        match settings_with_hook(&old, &command).map_err(|e| format!("{}: {e}", path.display()))? {
            Some(new) => {
                write_config(&path, &old, &new)?;
                println!("Claude Code hook added to {}.", path.display());
            }
            None => println!("Claude Code hook already in {}.", path.display()),
        }
    }
    println!("claude runs started from a Codex session now show as its subagent cards.");
    Ok(())
}

fn plugin_root() -> Result<PathBuf> {
    let exe = env::current_exe()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    for dir in exe.ancestors().skip(1).take(4) {
        if dir.join("herdr-plugin.toml").is_file() {
            return Ok(crate::platform::simplify(dir.to_path_buf()));
        }
    }
    Err("Cannot find herdr-plugin.toml beside this installation".into())
}
fn invoke(args: &[&str], config: &Path) -> Result<()> {
    let (ok, out, err) = crate::client::command_env(
        &herdr_bin(),
        args,
        Duration::from_secs(20),
        Some(("HERDR_CONFIG_PATH", config.as_os_str())),
    )?;
    if ok {
        if !out.is_empty() {
            print!("{}", String::from_utf8_lossy(&out));
        }
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&err).trim().into())
    }
}
pub fn run(args: &[String]) -> Result<()> {
    let mut config = crate::platform::herdr_config();
    let (mut open, mut hook, mut claude) = (false, false, vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--config" => config = crate::sessions::expand(it.next().ok_or("Missing config path")?),
            "--open" => open = true,
            "--claude-hook" => hook = true,
            "--claude-config" => {
                claude.push(crate::sessions::expand(
                    it.next().ok_or("Missing Claude config folder")?,
                ));
                hook = true;
            }
            _ => return Err(format!("Unknown install argument: {a}")),
        }
    }
    // Follow an existing dotfiles symlink to preserve its target.
    if fs::symlink_metadata(&config).is_ok() {
        config = crate::platform::simplify(config.canonicalize().map_err(|e| e.to_string())?);
    } else if !config.is_absolute() {
        config = env::current_dir().map_err(|e| e.to_string())?.join(config);
    }
    let old = match fs::read_to_string(&config) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let (new, shortcut) = config_with_shortcut(&old)?;
    let root = plugin_root()?;
    invoke(
        &[
            "plugin",
            "link",
            root.to_str().ok_or("Invalid plugin path")?,
            "--enabled",
        ],
        &config,
    )?;
    if new != old {
        write_config(&config, &old, &new)?;
    }
    invoke(&["server", "reload-config"], &config)?;
    println!(
        "Herdr Agent Grid {} installed. {}",
        crate::VERSION,
        shortcut
            .map(|s| format!("Open with {s}."))
            .unwrap_or("Existing shortcut preserved.".into())
    );
    if hook {
        claude_hook(&claude)?;
    }
    if open {
        invoke(
            &["plugin", "action", "invoke", "herdr-agent-grid.open"],
            &config,
        )?;
    }
    Ok(())
}
pub fn write_config(path: &Path, old: &str, new: &str) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = parent.join(format!(".grid-config-{}-{stamp}", std::process::id()));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // New configs are private; Windows inherits the profile directory's ACL.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temp).map_err(|e| e.to_string())?;
        if path.exists() {
            let permissions = fs::metadata(path).map_err(|e| e.to_string())?.permissions();
            file.set_permissions(permissions)
                .map_err(|e| e.to_string())?;
        }
        file.write_all(new.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        if fs::read_to_string(path).unwrap_or_default() != old {
            return Err(format!(
                "{} changed during installation; retry without overwriting it",
                path.display()
            ));
        }
        if path.exists() {
            let backup = path.with_file_name(format!(
                "{}.bak-grid-{stamp}",
                path.file_name().unwrap().to_string_lossy()
            ));
            fs::copy(path, &backup).map_err(|e| e.to_string())?;
            println!("Config backup: {}", backup.display());
        }
        fs::rename(&temp, path).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
