# Automatic Quest Launch Implementation Plan

> **For agentic workers:** Use executing-plans to implement this plan inline.

**Goal:** Automatically open eligible enrolled Activity/platform quests once per
run while monitoring genuine server completion.

**Architecture:** Reuse `quest_launch_target` and `open_target`. Store the launch
attempt on the existing view so manual and automatic launches share it. Check
launch eligibility on scheduler ticks before the progress deadline.

**Tech Stack:** Existing Rust, Tokio and local HTTP test fixtures; no dependencies.

**Spec:** `docs/superpowers/specs/2026-12-18-auto-launch-design.md`

## Global Constraints

- Preserve credentials and saved config; 60-second scans and full server cooldowns.
- `--once` and `--check-config` must not launch or submit progress.
- Launching does not complete gameplay, join servers, or mark quests done.

## Review Focus

- A delayed progress request must not cause repeated browser launches.
- Disabled launching and ineligible quests must produce no OS open calls.
- A manually opened quest must not immediately open again automatically.
- A failed opener must not loop or prevent independent server monitoring.
- Server completion, including at enrollment, must prevent automatic opening.

## Task 1: Automatic launching and configuration

- [x] Add focused tests for the eligibility/state helper and mocked account loop,
  including opt-out, failure, manual deduplication and observational mode.
- [x] Run them and confirm they fail before implementation.
- [x] Add `Config.auto_launch`, the per-view attempt flag and validated target
  selection; use an injected opener in `run_account` for offline verification.
- [x] Reuse the attempt flag for manual launching. Keep Activity status honest.
- [x] Update example config, README and help with defaults and browser limitations.
- [x] Run formatting, Clippy, unit/CLI tests and release build. Review only the
  scoped diff and preserve the existing private config modification.

Final validation: formatting and Clippy passed; 56 Rust unit tests and 3 CLI tests
passed; release build and local release CLI checks passed. Independent review
found one enrollment scheduling delay, reproduced by a failing test and fixed.
The final test holds Activity/platform progress responses pending and verifies
one launch while scans continue. Saved configuration was preserved. Changes
remain local; real browser launches and fresh live completion were not tested.
