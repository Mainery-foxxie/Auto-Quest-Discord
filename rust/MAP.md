# Auto Quest Rust migration

Goal: a standalone Rust executable using existing config.json, with server-driven nonblocking cooldowns, 60-second scans and launch quest support. Python stays available as a fallback.

Source: main.py at origin/main 7bd31b1; local account/proxy compatibility is also preserved. Work is isolated from the user's dirty checkout.

- [x] Investigate original wait and reproduce in offline tests.
- [x] Fix Python rate-limit handling separately (10 offline tests passed).
- [x] Port quest/config helpers; six original helpers match 300/300 recorded cases and pass their gate.
- [x] Verify Rust API cooldowns and scheduling, including scans during a pending heartbeat.
- [x] Verify Activity/invite launch destinations and platform-status endpoint from public client source.
- [x] Build Windows release executable; 42 unit tests, 3 executable tests and Clippy pass.
- [x] Review and fix scheduler, input shutdown, account identity, scan reconciliation and one-time failure handling.
- [x] Prepare the verified Rust runner for publication alongside Python, with documented pull/run commands.
- [ ] Finish full application equivalence audit and app lift before retiring Python.

Decisions: see DECISIONS.md. Corrections: see RULES.md.

No production Discord API calls, enrollments or launches are part of testing.

The last obligations check reports 121 uncovered obligations and five unattested
families. Nothing was waived, attested or bound manually. The helper gate covers
six functions, with 24 errors compared by class; it does not prove full application
equivalence. Its fresh-input generator found no additional inputs outside the
recording. Keep Python and its local customizations available.
