//! Claude Code runs started from a Codex session. Codex passes its thread id
//! to the commands it runs as `CODEX_THREAD_ID`, so the Claude Code
//! SessionStart hook `herdr-agent-grid claude-hook` can record which thread
//! started a session. The grid reads these links to show the run as a
//! subagent card of that Codex session; nothing is guessed from command text.
use regex::Regex;
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Links of a thread that started no session for this long are removed.
const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);

static THREAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9A-Za-z][0-9A-Za-z-]{7,63}$").unwrap());
static SESSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$").unwrap()
});

/// One folder per Codex thread, with a `<session id>.json` link for each
/// Claude Code session that thread started.
pub fn links_dir() -> PathBuf {
    crate::platform::state_dir().join("claude-workers")
}

/// A Claude Code session started from a Codex thread.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub session_id: String,
    pub transcript: PathBuf,
    pub started_at: Option<f64>,
}

/// Records the session that a SessionStart hook `input` describes, when a
/// Codex thread in Herdr started it. `var` reads the hook's environment.
/// Returns the link file, or `None` when there is nothing to record.
pub fn record(
    input: &str,
    var: impl Fn(&str) -> Option<String>,
    dir: &Path,
    now: f64,
) -> Option<PathBuf> {
    if var("HERDR_ENV").as_deref() != Some("1") {
        return None;
    }
    let thread = var("CODEX_THREAD_ID").filter(|t| THREAD.is_match(t))?;
    let hook: Value = serde_json::from_str(input).ok()?;
    if hook["hook_event_name"]
        .as_str()
        .is_some_and(|e| e != "SessionStart")
        || !hook["agent_id"].is_null()
    {
        return None;
    }
    let session = hook["session_id"]
        .as_str()
        .filter(|s| SESSION.is_match(s))?;
    let transcript = hook["transcript_path"]
        .as_str()
        .filter(|s| !s.trim().is_empty())?;
    let folder = dir.join(&thread);
    fs::create_dir_all(&folder).ok()?;
    let path = folder.join(format!("{session}.json"));
    let temp = folder.join(format!(".{session}.{}.tmp", std::process::id()));
    let link = json!({
        "session_id": session,
        "thread_id": thread,
        "transcript_path": transcript,
        "started_at": now,
        "source": hook["source"],
        "entrypoint": var("CLAUDE_CODE_ENTRYPOINT"),
    });
    if fs::write(&temp, link.to_string())
        .and_then(|_| fs::rename(&temp, &path))
        .is_err()
    {
        let _ = fs::remove_file(&temp);
        return None;
    }
    prune(dir, &thread);
    Some(path)
}

/// Removes the links of threads that have not started a session for a while.
fn prune(dir: &Path, current: &str) {
    let (Ok(entries), Some(cutoff)) = (fs::read_dir(dir), SystemTime::now().checked_sub(KEEP))
    else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name != current
            && THREAD.is_match(&name)
            && entry.file_type().is_ok_and(|t| t.is_dir())
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t < cutoff)
        {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The `claude-hook` command. It prints nothing, since SessionStart output
/// would reach the model, and always succeeds, so it cannot disturb Claude.
pub fn run() {
    let mut input = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut input);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    record(
        &input,
        |k| std::env::var(k).ok().filter(|v| !v.is_empty()),
        &links_dir(),
        now,
    );
}

/// The link files recorded for a Codex thread.
pub fn files(dir: &Path, thread: &str) -> Vec<PathBuf> {
    if !THREAD.is_match(thread) {
        return vec![];
    }
    let Ok(entries) = fs::read_dir(dir.join(thread)) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect()
}

/// The link in one of `thread`'s files, when it is well formed.
pub fn parse(path: &Path, thread: &str) -> Option<Link> {
    let id = path
        .file_name()?
        .to_str()?
        .strip_suffix(".json")
        .filter(|id| SESSION.is_match(id))?;
    let v = crate::sessions::read_object(path, 16384, false);
    if v["session_id"] != id || v["thread_id"] != thread {
        return None;
    }
    Some(Link {
        session_id: id.into(),
        transcript: PathBuf::from(v["transcript_path"].as_str()?),
        started_at: crate::telemetry::number(&v["started_at"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const THREAD_ID: &str = "01a278a0-dba6-79f2-9d45-f0fff7f7f98d";
    const SESSION_ID: &str = "33333333-3333-3333-3333-333333333333";

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k| map.get(k).cloned()
    }

    fn input(session: &str) -> String {
        json!({
            "hook_event_name": "SessionStart",
            "session_id": session,
            "transcript_path": format!("/claude/projects/w/{session}.jsonl"),
            "source": "startup",
        })
        .to_string()
    }

    #[test]
    fn a_session_started_from_codex_in_herdr_is_linked_to_its_thread() {
        let dir = tempfile::tempdir().unwrap();
        let codex = env(&[
            ("HERDR_ENV", "1"),
            ("CODEX_THREAD_ID", THREAD_ID),
            ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        ]);
        let path = record(&input(SESSION_ID), &codex, dir.path(), 1.5e9).unwrap();
        assert_eq!(
            path,
            dir.path()
                .join(THREAD_ID)
                .join(format!("{SESSION_ID}.json"))
        );
        assert_eq!(files(dir.path(), THREAD_ID), vec![path.clone()]);
        assert_eq!(
            parse(&path, THREAD_ID),
            Some(Link {
                session_id: SESSION_ID.into(),
                transcript: format!("/claude/projects/w/{SESSION_ID}.jsonl").into(),
                started_at: Some(1.5e9),
            })
        );
        // A link is only valid in its own thread's folder.
        assert_eq!(parse(&path, "01a278a0-0000-0000-0000-000000000000"), None);
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"entrypoint\":\"sdk-cli\""), "{written}");
        // Resuming the session records it again, without leaving temp files.
        record(&input(SESSION_ID), &codex, dir.path(), 1.6e9).unwrap();
        assert_eq!(parse(&path, THREAD_ID).unwrap().started_at, Some(1.6e9));
        assert_eq!(fs::read_dir(dir.path().join(THREAD_ID)).unwrap().count(), 1);
    }

    #[test]
    fn other_sessions_and_unsafe_values_are_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let codex = env(&[("HERDR_ENV", "1"), ("CODEX_THREAD_ID", THREAD_ID)]);
        let outside = env(&[("CODEX_THREAD_ID", THREAD_ID)]);
        let plain = env(&[("HERDR_ENV", "1")]);
        let traversal = env(&[("HERDR_ENV", "1"), ("CODEX_THREAD_ID", "../../escape")]);
        assert_eq!(record(&input(SESSION_ID), &outside, dir.path(), 1.0), None);
        assert_eq!(record(&input(SESSION_ID), &plain, dir.path(), 1.0), None);
        assert_eq!(
            record(&input(SESSION_ID), &traversal, dir.path(), 1.0),
            None
        );
        assert_eq!(record(&input("../x"), &codex, dir.path(), 1.0), None);
        assert_eq!(record("not json", &codex, dir.path(), 1.0), None);
        let mut subagent: Value = serde_json::from_str(&input(SESSION_ID)).unwrap();
        subagent["agent_id"] = json!("a1");
        assert_eq!(record(&subagent.to_string(), &codex, dir.path(), 1.0), None);
        let mut other: Value = serde_json::from_str(&input(SESSION_ID)).unwrap();
        other["hook_event_name"] = json!("UserPromptSubmit");
        assert_eq!(record(&other.to_string(), &codex, dir.path(), 1.0), None);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(files(dir.path(), "..").is_empty());
    }

    // Windows opens a folder only with backup semantics; Unix covers the rule.
    #[cfg(unix)]
    #[test]
    fn links_of_threads_idle_for_a_month_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("01a00000-0000-7000-8000-000000000000");
        fs::create_dir_all(&old).unwrap();
        let month_ago = SystemTime::now() - KEEP - Duration::from_secs(60);
        fs::File::open(&old)
            .and_then(|f| f.set_modified(month_ago))
            .unwrap();
        let unrelated = dir.path().join("notes.txt");
        fs::write(&unrelated, "kept").unwrap();
        let codex = env(&[("HERDR_ENV", "1"), ("CODEX_THREAD_ID", THREAD_ID)]);
        record(&input(SESSION_ID), &codex, dir.path(), 1.0).unwrap();
        assert!(!old.exists());
        assert!(unrelated.exists());
        assert!(dir.path().join(THREAD_ID).exists());
    }
}
