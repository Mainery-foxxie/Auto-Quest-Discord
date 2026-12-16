# Port rules

Behavior the port must keep exactly, learned from corrections. Every agent prompt rust-anything writes includes these rules. Edit them by hand, or add one with `rust-anything rules --add`.

- Read Discord rate-limit headers and retry_after in seconds, store monotonic deadlines, and defer requests without calling sleep() or wait() in rate-limit handling.
- Keep the default idle scan interval at exactly 60 seconds. Server cooldowns may be longer and must never be truncated.
- Support actual launch-type quests using verified launch workflows; never guess an endpoint or claim server completion without confirmation.
- Retain existing JSON config and account credentials locally; publish no tokens or personal quest data.
- The user explicitly chose a Rust-only cutover: remove the Python runner, Python tests and comparison bindings; keep existing config.json and preserve uncommitted originals in a private backup outside the repository. Do not claim complete legacy equivalence from the helper gate.
