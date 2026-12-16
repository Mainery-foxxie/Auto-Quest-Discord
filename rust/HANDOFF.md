# Verification and remaining work

The standalone Rust runner is in `app/` and has no Python runtime dependency.
The original `main.py` remains available, with the enrollment cooldown fix.

Verified on Windows: 42 Rust unit tests, 3 executable tests, warning-free Clippy,
10 Python cooldown tests, an optimized release build, and local-only validation
of the user's two-account config (60-second scans, 20-second heartbeat cadence).
The independent review's functional findings have focused regression coverage.

`main-rs/` is separate helper characterization scaffolding. Its gate passes all
300 recorded cases. Errors are compared by class, not message. Coverage is 227 of
1177 original Python lines; the gate did not generate novel held-out inputs.

The full application migration is not signed off: 121 uncovered obligations and
five unattested families remain; `app lift` has not passed. No obligations were
waived, attested or bound manually. See `MAP.md`, `DECISIONS.md`, and `RULES.md`
before continuing that proof. Retain Python until it is complete.

Real Discord enrollments, Activity launches, invite joins, Linux/macOS execution
and Android/Termux device behavior were not tested. The workflow runs Cargo gates
on Windows, Linux and macOS after publication. No speedup claim is made.
