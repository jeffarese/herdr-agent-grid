use herdr_agent_grid::{model::Agent, sessions::Telemetry};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, io::Write, path::Path};
fn write(path: &Path, records: &[Value], append: bool) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!append)
        .append(append)
        .open(path)
        .unwrap();
    for r in records {
        writeln!(file, "{r}").unwrap();
    }
}
fn message(id: &str) -> Value {
    json!({"type":"assistant","isSidechain":true,"timestamp":"2026-10-04T10:00:00Z","effort":"high","message":{"id":id,"model":"claude-opus-5-5","content":[],"usage":{"input_tokens":1000,"output_tokens":100}}})
}
#[test]
fn exact_parent_discovery_children_completion_resume_and_rotation() {
    for provider in ["claude", "codex"] {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("store");
        let id = "11111111-1111-1111-1111-111111111111";
        let path = store.join(format!("{id}.jsonl"));
        let child;
        if provider == "claude" {
            write(
                &path,
                &[json!({"type":"cost-state","totalCostUSD":1.25})],
                false,
            );
            child = path.with_extension("").join("subagents/agent-child.jsonl");
            write(&child, &[message("m1")], false);
            fs::write(
                child.with_extension("meta.json"),
                "{\"description\":\"Synthetic reviewer\"}",
            )
            .unwrap();
            let outside = dir.path().join("outside.jsonl");
            write(&outside, &[message("outside")], false);
            // Windows symlinks need extra privileges; Unix covers the escape check.
            #[cfg(unix)]
            std::os::unix::fs::symlink(outside, child.parent().unwrap().join("agent-escape.jsonl"))
                .unwrap();
        } else {
            write(
                &path,
                &[json!({"type":"session_meta","payload":{"id":id}})],
                false,
            );
            child = store.join("child.jsonl");
            write(
                &child,
                &[
                    json!({"type":"session_meta","payload":{"id":"child","parent_thread_id":id,"agent_nickname":"Synthetic reviewer"}}),
                    json!({"type":"turn_context","payload":{"model":"gpt-6.1-sol","effort":"high"}}),
                    json!({"type":"token_usage_record","payload":{"thread_token_usage":{"total_tokens":1100,"input_tokens":1000,"output_tokens":100}}}),
                ],
                false,
            );
            write(
                &store.join("unrelated.jsonl"),
                &[
                    json!({"type":"session_meta","payload":{"id":"unrelated","parent_thread_id":"other"}}),
                ],
                false,
            );
            write(
                &store.join("guardian.jsonl"),
                &[
                    json!({"type":"session_meta","payload":{"id":"guardian","parent_thread_id":id,"source":{"subagent":{"other":"guardian"}}}}),
                ],
                false,
            );
        }
        let mut telemetry = Telemetry::with_roots(HashMap::from([(provider.into(), vec![store])]));
        let a = Agent {
            pane_id: "p1".into(),
            kind: provider.into(),
            status: "working".into(),
            session_kind: "id".into(),
            session_ref: id.into(),
            ..Default::default()
        };
        let first = telemetry.read(&a);
        assert_eq!(first.subagents.len(), 1);
        assert!(first.subagents[0].estimated_cost.is_some());
        let finish = if provider == "claude" {
            let mut m = message("m2");
            m["timestamp"] = json!("2026-10-04T10:02:00Z");
            m["message"]["stop_reason"] = json!("end_turn");
            m
        } else {
            json!({"type":"event_msg","timestamp":"2026-10-04T10:02:00Z","payload":{"type":"task_complete"}})
        };
        write(&child, &[finish], true);
        assert_eq!(telemetry.read(&a).subagents[0].status, "done");
        let resume = if provider == "claude" {
            json!({"type":"user","timestamp":"2026-10-04T10:03:00Z","message":{"content":"Synthetic resume"}})
        } else {
            json!({"type":"event_msg","timestamp":"2026-10-04T10:03:00Z","payload":{"type":"task_started"}})
        };
        write(&child, &[resume], true);
        assert_eq!(telemetry.read(&a).subagents[0].status, "working");
        assert_eq!(
            first.subagents[0].status,
            if provider == "claude" {
                "working"
            } else {
                "unknown"
            }
        );
        write(&child, &[json!({"type":"ignored"})], false);
        assert!(telemetry.read(&a).subagents[0].estimated_cost.is_none());
        let external = Agent {
            session_kind: "path".into(),
            session_ref: dir.path().join("outside.jsonl").display().to_string(),
            ..a.clone()
        };
        assert!(telemetry.read(&external).cost.is_none());
        telemetry.forget(&[]);
        assert_eq!(telemetry.read(&a).subagents.len(), 1);
    }
}
#[test]
fn codex_large_header_and_truncated_tail_keep_explicit_children() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("sessions");
    let id = "11111111-1111-1111-1111-111111111111";
    let path = store.join(format!("{id}.jsonl"));
    write(
        &path,
        &[
            json!({"type":"session_meta","payload":{"id":id,"base_instructions":"Synthetic ".repeat(5000)}}),
        ],
        false,
    );
    let ignored = json!({"type":"ignored","padding":"x".repeat(1000)});
    write(&path, &vec![ignored; 2200], true);
    write(
        &path,
        &[
            json!({"type":"turn_context","payload":{"model":"gpt-6.1-sol","effort":"high"}}),
            json!({"type":"token_usage_record","payload":{"thread_token_usage":{"input_tokens":2000,"output_tokens":100,"total_tokens":2100},"usage":{"input_tokens":1000,"output_tokens":50}}}),
        ],
        true,
    );
    write(
        &store.join("child.jsonl"),
        &[json!({"type":"session_meta","payload":{"id":"child","parent_thread_id":id}})],
        false,
    );
    let mut telemetry = Telemetry::with_roots(HashMap::from([("codex".into(), vec![store])]));
    let a = Agent {
        pane_id: "p1".into(),
        kind: "codex".into(),
        session_kind: "path".into(),
        session_ref: path.display().to_string(),
        ..Default::default()
    };
    let metrics = telemetry.read(&a);
    assert!(metrics.estimate_partial);
    assert_eq!(metrics.tokens, Some(2100));
    assert_eq!(metrics.subagents.len(), 1);
}

#[test]
fn nested_codex_costs_and_transcript_aliases_are_counted_once() {
    use herdr_agent_grid::costs;
    let dir = tempfile::tempdir().unwrap();
    let id = "11111111-1111-1111-1111-111111111111";
    let store = dir.path();
    for (name, parent) in [(id, ""), ("child", id), ("grandchild", "child")] {
        write(
            &store.join(format!("{name}.jsonl")),
            &[
                json!({"type":"session_meta","payload":{"id":name,"parent_thread_id":parent}}),
                json!({"type":"turn_context","payload":{"model":"gpt-6.1-sol"}}),
                json!({"type":"token_usage_record","payload":{"thread_token_usage":{"input_tokens":1000,"output_tokens":100,"total_tokens":1100}}}),
            ],
            false,
        );
    }
    let mut telemetry =
        Telemetry::with_roots(HashMap::from([("codex".into(), vec![store.into()])]));
    let a = Agent {
        kind: "codex".into(),
        pane_id: "root".into(),
        session_kind: "id".into(),
        session_ref: id.into(),
        ..Default::default()
    };
    let root = telemetry.read(&a);
    assert_eq!(root.subagents.len(), 2);
    let own = root.estimated_cost.unwrap();
    assert!((costs::total(&root).amount.unwrap() - 3.0 * own).abs() < 1e-8);
    let alias = Agent {
        session_kind: "path".into(),
        session_ref: store.join(format!("{id}.jsonl")).display().to_string(),
        ..a.clone()
    };
    assert_eq!(root.session_key, telemetry.read(&alias).session_key);
    let child = Agent {
        pane_id: "child".into(),
        session_kind: "path".into(),
        session_ref: store.join("child.jsonl").display().to_string(),
        ..a
    };
    let child_metrics = telemetry.read(&child);
    assert_eq!(child_metrics.subagents.len(), 1);
    let sub = root.subagents.iter().find(|c| c.id == "child").unwrap();
    assert_eq!(sub.session_key, child_metrics.session_key);
    assert_eq!(
        sub.descendant_keys,
        vec![child_metrics.subagents[0].session_key.clone()]
    );
    let all = costs::overview(&[
        (root.session_key.clone(), Some(&root)),
        (child_metrics.session_key.clone(), Some(&child_metrics)),
    ])
    .0;
    assert!((all.amount.unwrap() - 3.0 * own).abs() < 1e-8);
    // Re-reading cached cursors must not add costs a second time.
    assert_eq!(costs::total(&telemetry.read(&alias)), costs::total(&root));
}

fn bash(id: &str, at: &str, input: Value) -> Value {
    json!({"type":"assistant","timestamp":at,"message":{"id":format!("msg-{id}"),"model":"claude-opus-5-5","content":[{"type":"tool_use","id":id,"name":"Bash","input":input}]}})
}
fn bash_result(id: &str, at: &str, text: &str, error: bool, result: Value) -> Value {
    json!({"type":"user","timestamp":at,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":text,"is_error":error}]},"toolUseResult":result})
}

#[test]
fn codex_exec_commands_are_recognised_with_model_and_effort() {
    use herdr_agent_grid::telemetry::codex_exec;
    let some = |model: &str, effort: &str| Some((model.to_owned(), effort.to_owned()));
    assert_eq!(codex_exec("codex exec 'Review the diff'"), some("", ""));
    assert_eq!(
        codex_exec(
            "cd /tmp/w && timeout 600 codex -m gpt-6.1-sol exec --json -c model_reasoning_effort=\"high\" - < prompt.md 2>&1 | tail -5"
        ),
        some("gpt-6.1-sol", "high")
    );
    assert_eq!(
        codex_exec("FOO=1 npx -y @openai/codex exec --model=gpt-6.1-sol \"fix it\""),
        some("gpt-6.1-sol", "")
    );
    assert_eq!(
        codex_exec("/opt/bin/codex e --config model=gpt-6.1-sol x"),
        some("gpt-6.1-sol", "")
    );
    for other in [
        "echo codex exec",
        "rg 'codex exec' src",
        "codex 'explain exec'",
        "codex resume --last",
        "which codex",
        "git commit -m 'codex exec'",
        "ls",
    ] {
        assert_eq!(codex_exec(other), None, "{other}");
    }
}

#[test]
fn codex_exec_workers_of_a_claude_session_become_subagent_cards() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude");
    let codex = dir.path().join("codex");
    let id = "22222222-2222-2222-2222-222222222222";
    let thread = "0199aaaa-bbbb-7ccc-8ddd-eeeeeeeeeeee";
    let parent = claude.join(format!("{id}.jsonl"));
    write(
        &codex.join(format!("2026/12/14/rollout-{thread}.jsonl")),
        &[
            json!({"type":"session_meta","payload":{"id":thread,"originator":"codex_exec"}}),
            json!({"type":"turn_context","payload":{"model":"gpt-6.1-sol","effort":"high"}}),
            json!({"type":"token_usage_record","payload":{"thread_token_usage":{"total_tokens":1100,"input_tokens":1000,"output_tokens":100}}}),
        ],
        false,
    );
    write(
        &parent,
        &[
            bash(
                "t-fg",
                "2026-12-14T10:00:00Z",
                json!({"command":"codex exec -m gpt-6.1-sol 'Review the diff'","description":"Review the diff"}),
            ),
            bash(
                "t-bg",
                "2026-12-14T10:00:01Z",
                json!({"command":"codex exec --json -c model_reasoning_effort=low 'Write tests'","description":"Write tests","run_in_background":true}),
            ),
            bash(
                "t-err",
                "2026-12-14T10:00:02Z",
                json!({"command":"codex exec 'Broken run'"}),
            ),
            bash(
                "t-ls",
                "2026-12-14T10:00:03Z",
                json!({"command":"ls -la","description":"List files"}),
            ),
            bash_result(
                "t-bg",
                "2026-12-14T10:00:04Z",
                "Command running in background with ID: bg42. Output is being written to: /tmp/bg42.output",
                false,
                json!({"stdout":"","stderr":"","interrupted":false,"isImage":false,"backgroundTaskId":"bg42"}),
            ),
            bash_result(
                "t-err",
                "2026-12-14T10:00:05Z",
                "Error: Exit code 1",
                true,
                json!("Error: Exit code 1"),
            ),
            bash_result(
                "t-ls",
                "2026-12-14T10:00:06Z",
                "total 0",
                false,
                json!({"stdout":"total 0","stderr":"","interrupted":false}),
            ),
        ],
        false,
    );
    let mut telemetry = Telemetry::with_roots(HashMap::from([
        ("claude".into(), vec![claude]),
        ("codex".into(), vec![codex.clone()]),
    ]));
    let a = Agent {
        pane_id: "p1".into(),
        kind: "claude".into(),
        status: "working".into(),
        session_kind: "id".into(),
        session_ref: id.into(),
        ..Default::default()
    };
    let cards = |m: &herdr_agent_grid::model::Metrics| -> HashMap<String, herdr_agent_grid::model::Subagent> {
        m.subagents.iter().map(|c| (c.id.clone(), c.clone())).collect()
    };
    let first = cards(&telemetry.read(&a));
    assert_eq!(first.len(), 3, "only codex exec calls become cards");
    let fg = &first["t-fg"];
    assert_eq!(
        (
            fg.name.as_str(),
            fg.status.as_str(),
            fg.model.as_str(),
            fg.provider.as_str()
        ),
        ("Review the diff", "working", "gpt-6.1-sol", "codex")
    );
    assert!(fg.estimated_cost.is_none());
    let bg = &first["t-bg"];
    assert_eq!((bg.status.as_str(), bg.effort.as_str()), ("working", "low"));
    let err = &first["t-err"];
    assert_eq!(
        (err.name.as_str(), err.status.as_str()),
        ("codex exec 'Broken run'", "failed")
    );
    assert_eq!(err.duration_s, Some(3.0));

    // The foreground run reports its session id: the card picks up the rollout.
    write(
        &parent,
        &[
            bash_result(
                "t-fg",
                "2026-12-14T10:01:00Z",
                "",
                false,
                json!({"stdout":"Looks good.","stderr":format!("OpenAI Codex\n--------\nmodel: gpt-6.1-sol\nsession id: {thread}\n--------"),"interrupted":false}),
            ),
            json!({"type":"user","timestamp":"2026-12-14T10:02:00Z","message":{"role":"user","content":"<task-notification>\n<task-id>bg42</task-id>\n<tool-use-id>t-bg</tool-use-id>\n<status>failed</status>\n<summary>Background command \"Write tests\" failed with exit code 1</summary>\n</task-notification>"}}),
        ],
        true,
    );
    let m = telemetry.read(&a);
    let next = cards(&m);
    assert_eq!(next.len(), 3);
    let fg = &next["t-fg"];
    assert_eq!(fg.status, "done");
    assert_eq!(fg.duration_s, Some(60.0));
    assert!(fg.estimated_cost.is_some());
    assert!(fg.session_key.starts_with("codex:"), "{}", fg.session_key);
    assert_eq!(next["t-bg"].status, "failed");
    assert_eq!(fg.metrics.as_ref().unwrap().tokens, Some(1100));
    // The worker's estimate counts towards the parent's combined cost.
    let total = herdr_agent_grid::costs::children(&m);
    assert!((total.amount.unwrap() - fg.estimated_cost.unwrap()).abs() < 1e-9);
    assert!(
        total.partial,
        "unpriced workers keep the total a lower bound"
    );
}
