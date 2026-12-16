# Migration decisions

## ADR-001: Standalone Rust CLI
Status: accepted from user request (2026-12-16).
Keep Python as reference/fallback; run the Rust app with Cargo or its compiled executable. No Python runtime in the Rust execution path. Keep the terminal quest list and numeric pause/resume.

## ADR-002: Existing config compatibility
Status: implementation choice (2026-12-16).
Accept ACCOUNTS, TOKENS, TOKEN_DISCORD, PROXY, POLL_INTERVAL, HEARTBEAT_INTERVAL, AUTO_ACCEPT, LOG_PROGRESS and DEBUG. Use 60 seconds for scans by default. Never publish config.json or personal quest dumps.

## ADR-003: Deadline scheduling
Status: requested by user (2026-12-16).
Read API rate-limit headers/body in seconds, use monotonic deadlines for routes, learned buckets and global limits. Rate-limit handling contains no sleep/wait. Async interval ticks drive scans and workers; a task that is limited returns control immediately. Do not shorten Discord's cooldown.

## ADR-004: Deliberate fixes while migrating
Status: requested by user (2026-12-16).
Nonblocking API cooldowns, exact default scan interval, and launch-type quest support are requested behavior changes. The port must not falsely claim completion based on an attempted request. Achievement quests still require actual activity completion. Record and test helper behavior separately from these changes.

## ADR-005: Platforms and scope
Status: implementation choice (2026-12-16).
Use Tokio, reqwest with Rustls and SOCKS, serde_json, chrono, base64 and rand. Build and run tests on this Windows host; document Cargo use on Linux, macOS and Termux without claiming device verification. Preserve the existing Python entry point and add Rust as the recommended entry point only after its checks pass.

## ADR-006: Remove the legacy implementation
Status: accepted from explicit user request (2026-12-16); supersedes the fallback and layout choices in ADR-001 and ADR-005.
The user asked to delete the Python implementation after the preceding report of incomplete application equivalence. Move the existing standalone crate to the repository root, remove the legacy runner, dependencies, tests, comparison bindings and recording helpers, and use Cargo for every build and test. Preserve config.json and archive uncommitted originals outside the repository before removal. Prior versions remain in Git history.

This is a user-directed cutover, not a new passing legacy equivalence verdict. The earlier audit had 121 uncovered obligations and five unattested families; none was waived or attested, and app lift did not pass. Keep that limitation in the historical record without shipping obsolete runnable scaffolding.
