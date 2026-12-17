# Discord Quest Runner

A standalone Rust app that scans available Discord quests, optionally enrolls,
and runs supported video and play tasks. It also opens supported Discord Activity
and platform quest links. Completion always requires Discord's confirmation.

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

The source is entirely Rust. The previous runner and migration tooling were
removed at the user's request; earlier versions remain available in Git history.
Your `config.json` continues to use the same format.

## Configuration

```json
{
  "TOKENS": ["YOUR_DISCORD_TOKEN"],
  "POLL_INTERVAL": 60,
  "HEARTBEAT_INTERVAL": 20,
  "AUTO_ACCEPT": true,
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
| `--once` | Authenticate and scan once, without enrolling or submitting progress. |
| Quest number + Enter | Pause or resume that quest during an interactive run. |
| `launch <number>` | Open the quest's game page, Discord Activity or invite. |
| Ctrl+C | Stop the runner. |

Video tasks, play/stream heartbeats, account scans and API cooldowns use separate
schedules. New unknown task names remain visible as unsupported. Achievement
quests require completing the actual activity. The displayed progress uses
seconds for timed tasks and counts for achievements.

Platform quests (`ACHIEVEMENT_IN_PLATFORM`) can open Discord invites and refresh
status through `/quests/{id}/in-platform/check`. Accept invites inside Discord.
Activity launch links use the task's application IDs before the legacy
application field. Other quest types open the HTTPS link in `cta_config`, falling
back to the legacy application link. This opens the publisher or store page;
start the installed game from there when needed. If a platform or Activity
quest has no safe direct destination, `launch` opens Discord Quest Home instead
of an arbitrary deep link. Opening a link never marks a quest complete.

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
