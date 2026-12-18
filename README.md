# Discord Quest Runner

A standalone Rust app that scans available Discord quests, optionally enrolls,
and runs supported video and play tasks. It automatically opens enrolled Discord
Activity and platform quests once per run. Completion always requires Discord's
confirmation; gameplay and accepting invites still happen in the app.

## Run

Install stable [Rust](https://rustup.rs/), then run from the repository root:

```sh
git clone https://github.com/Mainery-foxxie/Auto-Quest-Discord
cd Auto-Quest-Discord
cargo build --release --locked
```

For a new installation, copy `config.json.example` to `config.json` and enter your
own account token. Keep an existing config when updating.

```powershell
# Windows PowerShell — new installations only:
Copy-Item config.json.example config.json
```

```sh
# Linux, macOS or Termux — new installations only:
cp -n config.json.example config.json
```

Validate the config locally, then start:

```sh
cargo run --release --locked -- --check-config
cargo run --release --locked
```

After building, you can also run `target/release/auto-quest.exe` on Windows or
`./target/release/auto-quest` on Linux/macOS. The executable needs no language
runtime. On Termux, install `git`, `rust` and `clang` with `pkg install` before
building. Termux requires device verification.

## Update an existing installation

```sh
git pull --ff-only
cargo build --release --locked
```

The quest engine and desktop CLI are entirely Rust. The previous runner and migration tooling were
removed at the user's request; earlier versions remain available in Git history.
The mobile shell adds a bundled HTML/CSS/JavaScript interface. Your `config.json`
continues to use the same format.

## Configuration

```json
{
  "TOKENS": ["YOUR_DISCORD_TOKEN"],
  "POLL_INTERVAL": 60,
  "HEARTBEAT_INTERVAL": 20,
  "AUTO_ACCEPT": true,
  "AUTO_LAUNCH": true,
  "LOG_PROGRESS": true,
  "DEBUG": false
}
```

| Option | Default | Meaning |
| --- | --- | --- |
| `ACCOUNTS` | — | Preferred: account objects with `token`, optional `proxy` and `country`; strings are also accepted. |
| `TOKENS` | — | List of account tokens when `ACCOUNTS` is absent. |
| `TOKEN_DISCORD` | — | Legacy single account token when neither list is present. |
| `PROXY` | — | Global proxy fallback, as a URL or an `http`/`https` map. |
| `POLL_INTERVAL` | `60` | Seconds between quest scan ticks. |
| `HEARTBEAT_INTERVAL` | `20` | Seconds between play/stream progress requests. |
| `AUTO_ACCEPT` | `true` | Enroll eligible supported quests automatically. |
| `AUTO_LAUNCH` | `true` | Open enrolled Activity/platform quests once per run; set `false` to open only on command. |
| `LOG_PROGRESS` | `true` | Print server-reported progress. |
| `DEBUG` | `false` | Accepted for compatibility with existing config files. |

For per-account proxies:

```json
{
  "ACCOUNTS": [
    {"token": "TOKEN_1", "proxy": "http://user:pass@host:8080", "country": "US"},
    {"token": "TOKEN_2", "proxy": "socks5h://user:pass@host:1080", "country": "JP"}
  ]
}
```

The configured country selects locale headers. With a proxy, the app attempts
to detect its exit country and timezone; an explicit country takes priority.
Tokens and proxy credentials are excluded from errors and build output.

Use a separate desktop authentication session for this runner. In the Windows
live test, reusing a Chrome session with desktop client metadata invalidated its
token shortly after a successful login. Creating a separate session through
Discord's authentication handoff preserved both logins and allowed server
progress to increase. Matching user-agent metadata alone did not fix the shared
session. A revoked token needs a new session; the runner cannot refresh it.

## Commands and controls

| Command | Behavior |
| --- | --- |
| `--help` | Show CLI options. |
| `--config FILE` | Read a different JSON config. |
| `--check-config` | Validate locally without network access. |
| `--once` | Authenticate and scan once, without enrolling, launching or submitting progress. |
| Quest number + Enter | Pause or resume that quest during an interactive run. |
| `launch <number>` | Open or retry the quest's game page, Discord Activity or invite. |
| Ctrl+C | Stop the runner. |

Video tasks, play/stream heartbeats, account scans and API cooldowns use separate
schedules. New unknown task names remain visible as unsupported. Achievement
quests require completing the actual activity. The displayed progress uses
seconds for timed tasks and counts for achievements.

With `AUTO_LAUNCH` enabled, enrolled `PLAY_ACTIVITY`, `ACHIEVEMENT_IN_ACTIVITY`
and `ACHIEVEMENT_IN_PLATFORM` quests open automatically, including when the runner
has no terminal input. Paused, restricted, unavailable, expired, completed and
unenrolled quests do not open. Each quest gets one automatic attempt per run;
scans, API cooldowns and pause/resume do not reopen it. A manual launch also counts
as that attempt. Use `launch <number>` to retry a failed opening, or restart the
runner for a new automatic attempt. Other quest types retain manual launch support.

Links use your system browser or Discord client. Check that it is signed into the
same Discord account as the runner: opening a link does not transfer the runner's
credentials or proxy settings. Server scans continue for the configured account.
An unavailable browser does not stop those scans or mark a quest complete.

Platform quests (`ACHIEVEMENT_IN_PLATFORM`) can open Discord invites and refresh
status through `/quests/{id}/in-platform/check`. Accept invites inside Discord.
Activity launch links use the task's application IDs before the legacy
application field. Other quest types open the HTTPS link in `cta_config`, falling
back to the legacy application link. This opens the publisher or store page;
start the installed game from there when needed. If a platform or Activity
quest has no safe direct destination, `launch` opens Discord Quest Home instead
of an arbitrary deep link. Opening a link never marks a quest complete.

## Mobile app (Android and iOS)

The shared mobile app lives in [`mobile/`](mobile/README.md). It wraps the Rust
runner with account/config import, Start/Stop, quest progress, Pause/Resume and
Open Quest. The Android build produces a development APK; the iOS build requires
macOS/Xcode and produces an unsigned IPA unless you configure Apple signing.

Mobile credentials stay in memory for the run. Keep the app open: background
execution is not guaranteed. See the mobile README for installation/build
requirements and the manually triggered `Mobile packages` workflow.

## API cooldowns

The app reads `retry_after`, `Retry-After`, `X-RateLimit-Reset-After`, shared bucket
and global headers. It records a monotonic deadline and immediately defers limited
requests, allowing permitted routes and other accounts to continue. Cooldown
handling contains no blocking `sleep()` or `wait()`.

Discord defines these delays in **seconds**: `3000.5` means about **50 minutes** on
the affected route. The default 60-second scan interval does not shorten that
cooldown or send requests before it expires. Async timers pace normal scheduling.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests use synthetic credentials and local HTTP mocks, including cooldown expiry,
permitted progress during enrollment limits, scans during a pending heartbeat,
config compatibility, launch links and executable behavior. CI runs these checks
on Windows, Linux and macOS. Live quest completion and Android behavior are not
established by the offline tests.

The earlier migration audit was partial. Removing the legacy source does not
establish full historical equivalence; this version is verified against its Rust
tests and the reported live checks.

## Notes

This app uses Discord's internal API. Account restrictions and server cooldowns
still apply. Keep your token private and review Discord's terms before use.

MIT license. [Discord server](https://discord.gg/BG9bYyK9nA).
