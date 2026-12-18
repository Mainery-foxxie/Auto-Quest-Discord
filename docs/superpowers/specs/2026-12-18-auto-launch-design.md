# Automatic Activity and platform launching

The user requested support after discussing the missing automatic launch path.
Implement automatic launching and authoritative completion monitoring in the Rust
runner. Actual gameplay and accepting server invites remain user actions.

Reuse the existing validated launch URLs and platform status endpoint. Opening
from each scan would repeat tabs; opening only on typed input requires manual
intervention. Instead, remember one launch attempt per quest for the current run
and launch after enrollment, independently of the progress request deadline.

`AUTO_LAUNCH` defaults to `true`; `false` keeps manual launching available. Only
`PLAY_ACTIVITY`, `ACHIEVEMENT_IN_ACTIVITY` and `ACHIEVEMENT_IN_PLATFORM` launch
automatically. Skip paused, restricted, unavailable, expired, completed and
unenrolled quests. A manual launch also consumes the automatic attempt. A failed
automatic attempt is logged and can be retried manually without reopening tabs
every scan. Restarting the process permits another attempt.

Keep `--once` and `--check-config` observational, default scans at 60 seconds,
server cooldowns intact, and credentials/configuration unchanged. Continue
monitoring the configured account; only Discord's completion status marks done.
The system browser/client may use a different Discord login and does not inherit
the API account's token or proxy. Document this limitation explicitly.

Scope: runner state and scheduling, config parsing/example, CLI help, README and
focused offline tests. Add no dependencies or browser/game automation framework.
Verify automatic dispatch without stdin, deduplication across scans and manual
launches, eligibility exclusions, failed opens, config opt-out, observational
modes, existing progress/cooldown behavior, and a release build. Do not replay
completed live quests or publish changes as part of this patch.
