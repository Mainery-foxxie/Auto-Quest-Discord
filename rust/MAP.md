# Auto Quest Rust migration

Goal: a standalone Rust executable using existing config.json, with server-driven nonblocking cooldowns, 60-second scans and launch quest support. The user explicitly requested removing the legacy implementation; ADR-006 records that cutover.

Source: main.py at origin/main 7bd31b1; local account/proxy compatibility is also preserved. Work is isolated from the user's dirty checkout.

- [x] Investigate original wait and reproduce in offline tests.
- [x] Fix Python rate-limit handling separately (10 offline tests passed).
- [x] Port quest/config helpers; six original helpers match 300/300 recorded cases and pass their gate.
- [x] Verify Rust API cooldowns and scheduling, including scans during a pending heartbeat.
- [x] Verify Activity/invite launch destinations and platform-status endpoint from public client source.
- [x] Build Windows release executable; 42 unit tests, 3 executable tests and Clippy pass.
- [x] Review and fix scheduler, input shutdown, account identity, scan reconciliation and one-time failure handling.
- [x] Publish the standalone runner in b53f2cd, with 45 passing Rust tests and cross-platform CI.
- [x] User authorized removal of the legacy implementation after the partial-audit report.
- [x] Move Cargo.toml, Cargo.lock, src/ and tests/ to the repository root; remove obsolete runtime and comparison tooling.
- [ ] Verify and publish the root Cargo project, then run the explicitly requested read-only Chrome-account check.

Decisions: see DECISIONS.md. Corrections: see RULES.md.

No production Discord API calls, enrollments or launches are part of testing.

The last historical obligations check reported 121 uncovered obligations and five
unattested families. Nothing was waived, attested or bound manually. The archived
helper gate covered six functions and did not establish full application equivalence.
The user chose removal rather than retaining a fallback. The previous files are
recoverable from b53f2cd and a private local backup; they are not runtime dependencies.
