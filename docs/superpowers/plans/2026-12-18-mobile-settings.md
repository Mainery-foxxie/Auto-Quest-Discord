# Mobile settings and recovery implementation plan

> **For agentic workers:** Use executing-plans inline, task by task.

**Goal:** Add useful setup controls and diagnose the reported mobile login failure.

**Architecture:** Reuse the shared Rust API/config and the current Tauri screen.
Expose sanitized connection results through a command; keep all credentials in
memory and preserve the existing runner's timing/cooldown/completion behavior.

**Tech stack:** Rust/Tokio/reqwest, Tauri 2, bundled HTML/CSS/JavaScript.

**Spec:** `docs/superpowers/specs/2026-12-18-mobile-settings-design.md`.

## Global constraints

- Defaults remain 60-second scans and 20-second heartbeats; honor server cooldowns.
- Check connection performs GET requests only and never advances quests.
- Never persist or return credentials or raw Discord responses.
- Preserve desktop behavior and the existing private config modification.
- Rebuild Android ARM64 debug APK and iOS ARM64 unsigned IPA for GitHub.

## Review focus

- HTTP 403 must not claim that the token is invalid; HTTP 401 must identify it.
- An account failing after a successful scan must not leave runnable stale rows.
- A connection check failing on one imported account must still report the others.
- Invalid timing values/imports must not start or misconfigure a session.
- Polling must not overwrite connection-check results or retain old login errors.

### Task 1: Shared connection diagnosis and stopped rows

Files: `src/runner.rs` and its existing fixture tests.

- [x] Add failing tests for initial/recheck 401 vs 403, safe GET-only connection
  results (success, invalid token, forbidden, cooldown, bad response/network), and
  failing account rows while other accounts keep running.
- [x] Run targeted tests and observe the missing behavior.
- [x] Add `ConnectionCheck { account, ok, message }`,
  `check_connection(Config) -> Vec<ConnectionCheck>` and fixture-testable
  `check_account(&Api, &str) -> ConnectionCheck`. Share login rejection wording.
  Mark only a failed account's rows stopped and expose `QuestView.stopped`.
- [x] Rerun focused tests, then root formatting/Clippy/tests.

### Task 2: Mobile settings and connection command

Files: `mobile/src-tauri/src/lib.rs`, `mobile/ui/{index.html,app.js,style.css}`,
`mobile/tests/ui.cjs`, and mobile package test script.

- [x] Add regression assertions for Show token, read-only connection checks,
  timing default/import/override/invalid values, stale results, failure recovery,
  credential clearing, and 320/390/768px light/dark layouts.
- [x] Observe UI failures, then wire `check_connection` through Tauri. Prevent
  overlapping Check/Start; validate settings with existing `Config::from_value`.
- [x] Add native settings disclosure, labeled numeric inputs, Show token and Check
  connection buttons. Distinguish saved results from running quests and display
  selected timing. Keep polling from repeating unchanged errors over other feedback.
- [x] Run UI tests, inspect captures and the UI detector; run mobile lifecycle
  tests, formatting and Clippy.

### Task 3: Package and deliver

Files: mobile version manifests/locks, `mobile/README.md`, release notes.

- [x] Bump mobile version to 0.1.1 and document settings/diagnostic limits.
- [ ] Review diff and run secret/config exclusion checks. Commit/push only intended
  source files to the approved build branch; preserve private config.
- [ ] Build both platforms through the existing GitHub workflow. Download and
  verify package IDs/version, architecture, signing state, CRC and private-file
  exclusions; run normal root checks on Windows/Linux/macOS.
- [ ] Publish verified APK/IPA as mobile-v0.1.1 prerelease assets, verify public
  links and matching checksums, then stop. Do not claim device or live login proof.
