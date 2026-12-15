# Changelog

## 2.3.0 — 2026-12-15

- Show `claude` runs started from a Codex session, such as `claude -p`
  reviewers, as Claude subagent cards of that session
  ([#5](https://github.com/jeffarese/herdr-agent-grid/issues/5)). An optional
  Claude Code SessionStart hook, added with `install --claude-hook` or
  `herdr-agent-grid claude-hook install`, records the Codex thread that
  started each run (`CODEX_THREAD_ID`). The card reads the run's own
  transcript for status, model, tokens and cost, and is named by its prompt.
- `codex exec --help` and other help lookups no longer get a worker card, and
  a `codex exec` call that Claude Code's permission check denies, or that you
  reject, gets none either.

## 2.2.0 — 2026-12-14

- Show `codex exec` workers started from a Claude Code session's Bash tool as
  Codex subagent cards ([#3](https://github.com/jeffarese/herdr-agent-grid/issues/3)),
  named by the call's description and with `Model@Effort` from `-m` and
  `-c model_reasoning_effort`. They finish from the tool result or, for
  background runs, the task notification. When the output names the Codex
  session, the card reads its rollout for tokens and estimated cost.

## 2.1.0 — 2026-10-16

- Support Windows ([#1](https://github.com/jeffarese/herdr-agent-grid/issues/1)):
  the manifest declares `windows`, a PowerShell installer (`install.ps1`)
  builds or downloads and verifies the native binary, and release archives
  cover Windows x86_64 and ARM64. On Windows the grid uses the Herdr CLI,
  `%USERPROFILE%` agent stores and `%APPDATA%\herdr\config.toml`.
- Run the native binary directly from the plugin action and pane on every
  platform, without a shell. The action is `herdr-agent-grid open`; `run.sh`
  is gone.

- Add subagent cards (`s`): each subagent of the selected agent, or of every
  agent (`a`), drawn as a full card with status, `Model@Effort`, latest call,
  message, time, tokens, API cost and trail. Enter focuses the parent's pane.
  Finished subagents' clocks stop at completion.

## 2.0.2 — 2026-10-05

- Add a Hide completed/stale toggle (`d`) for parent cards and child rows;
  parents with active children remain visible and costs retain full scope.
- Include subagent and nested Codex costs in estimated card and overview totals,
  deduplicate sessions also displayed as standalone tiles, and show the own /
  subagent / combined breakdown. Preserve lower bounds for missing usage and
  explicitly disclose unverified child inclusion in provider-reported totals.

## 2.0.1 — 2026-10-04

- Consolidate application code into `src/` and developer tasks into a Rust workspace.
- Add `cargo xtask` release packaging, benchmarks and production-rendered media.
- Exercise telemetry, pricing, sessions, terminal interaction and installation
  through Rust tests and fixed synthetic fixtures.

## 2.0.0

- Ship native macOS and Linux binaries for ARM64 and x86_64.
- Preserve the full dashboard, harness icons, themes, keyboard/mouse controls,
  working-first order, messages, costs, and scrollable subagent summaries.
- Support exact Claude/Codex session matching, bounded incremental transcripts,
  pricing, streaming deduplication, child completion and resume tracking.
- Keep Herdr I/O off the render thread; use immutable published snapshots,
  bounded concurrent fallback reads and Ratatui terminal cell diffs.
- Add fixture-based regression tests, real terminal regression tests,
  synthetic full-app benchmarks, four-platform CI and checksum release bundles.
- Keep the plugin ID and all existing shortcuts; preserve config comments,
  custom bindings, permissions and backups during upgrades.

## 1.1.1 — 2026-10-04

- Fill each tile's available space with child rows instead of a fixed first-child
  preview; show explicit ranges/overflow on compact tiles.
- Put working children first, distinguish working/total counts, and color
  completed children green. Read Claude end-turn signals and queued/delivered
  async completion notices, including completions from nested child transcripts.
- Freeze completed timers; reopen resumed children and ignore delayed notices
  belonging to an earlier invocation of the same child.
- Prioritize the child list in expanded details and add PgUp/PgDn scrolling,
  making every child reachable even on short terminals.
- Exclude background shell task notifications from child discovery.
- Cover nine-child tiles, twenty-child terminal scrolling and completion/resume
  handling with regression tests; update synthetic media and source notes.

## 1.1.0 — 2026-10-04

- Put the working-agent count and total inventory in a prominent header badge.
  Mark selection with a double border, inverted title bar and `SELECTED` label,
  retaining orange working and green completed colors.
- Show subagent counts and a compact child preview on parent cards. Expanded
  details list child name, `Model@Effort`, API cost and elapsed time.
- Match Claude children through the exact parent's subagent directory and
  spawn metadata; match Codex children by explicit parent thread IDs.
- Read child usage incrementally with the same reported/estimated/partial cost
  labels. Completed child timers stop; resumed Codex timers continue.
- Keep child costs separate from parent/overview totals to avoid double counting.
- Cache Codex metadata headers and refresh child discovery every three seconds;
  retain immutable child summaries in published snapshots.
- Update the synthetic demo and metric-source documentation.

## 1.0.1 — 2026-10-04

- Cache fleet totals per published snapshot and retain filtered inventories
  while navigating; index selection and card numbering by pane ID.
- Batch animation glyphs into same-color runs, preserving every cell and color.
- Avoid animation ticks for compact cards and reduce settled/reduced-motion
  polling while keeping keyboard input immediate.
- Publish terminal fallback results as they complete, so a slow pane does not
  hold back faster panes.
- Show the latest tool target in expanded details and wrap assistant messages
  by terminal cell width, retaining wide and combining characters.
- Add moving-frame, later-page, navigation and alternating paired benchmarks.

## 1.0.0 — 2026-10-04

- Rename the plugin to `herdr-agent-grid`.
- Show working agents first while retaining selection across status changes.
- Full-panel tiled agent cards with harness icons and `Model@Effort` headers.
- Orange working states, green completed states, phase cores and tool trails.
- Latest assistant messages with expanded context and message age.
- Reported API totals and labeled per-model estimates with coverage details.
- Incremental token/cost aggregation, snapshot/layout reuse, safe bounded text
  caches and changed-row terminal painting.
- Migrate legacy shortcut commands while preserving custom bindings.
- Add repeatable synthetic benchmarks, a 1080p demo film and launch materials.
