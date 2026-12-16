# Discord Quest Auto‑Completer

Automatically enrolls and completes Discord quests (watch video, play on desktop, etc.) using your account token.

## Rust version

The Rust runner uses your existing `config.json`. It scans every **60 seconds** by
default and tracks API cooldowns using Discord's `retry_after`, `Retry-After`,
`X-RateLimit-Reset-After`, bucket and global headers. A limited request returns
immediately and is deferred until its deadline; it never sleeps or waits inside
the rate-limit handler. Other permitted routes and accounts continue.

For example, `retry_after: 3000.5` means about **50 minutes** on that route. It is
not milliseconds. Scanning every 60 seconds cannot shorten Discord's cooldown.

Install stable [Rust](https://rustup.rs/), then run from the repository root:

```sh
git pull
cp config.json.example config.json  # Only for a new installation; keep an existing config.
# Edit config.json with your own token(s), then validate locally:
cargo run --manifest-path rust/app/Cargo.toml -- --check-config
cargo run --release --manifest-path rust/app/Cargo.toml
```

On PowerShell, use `Copy-Item config.json.example config.json` for a new installation.
To compile once and run the executable directly:

```sh
cargo build --release --manifest-path rust/app/Cargo.toml
# Windows:
.\rust\app\target\release\auto-quest.exe
# Linux/macOS/Termux:
./rust/app/target/release/auto-quest
```

Use `--config FILE` for another config path. `--check-config` validates without
network access. `--once` authenticates and scans once without enrolling or sending
progress. During an interactive run, enter a quest number to pause/resume it.

### Launch quests

Enter `launch <number>` to open a supported Discord Activity or platform quest
target. Activity task application IDs take priority over the legacy application
field. The runner recognizes `ACHIEVEMENT_IN_PLATFORM` and preserves its task
`deep_link`, alongside `PLAY_ACTIVITY` and `ACHIEVEMENT_IN_ACTIVITY` targets.
Discord must report progress/completion; opening a target does not complete it.
Platform quests open supported Discord invites and refresh their status through
Discord's `/in-platform/check` endpoint. Accept the invite inside Discord.
If a target requires a platform or unsupported URL scheme, open that quest in
Discord. The runner does not execute arbitrary game paths or shell commands.

The terminal list shows server progress and targets: counts for achievements and
seconds for timed tasks.
New unknown task names remain visible as unsupported rather than being silently
sent to an unrelated endpoint. The original Python runner remains available with
`python main.py`.

### Configuration compatibility and checks

Rust accepts `ACCOUNTS` objects (`token`, optional `proxy` and `country`), strings
in `TOKENS`, or legacy `TOKEN_DISCORD`. `PROXY` is an optional global fallback;
HTTP/HTTPS and SOCKS proxies are supported. Account tokens and proxy credentials
are never printed in errors. Preserve your config when pulling updates.

```sh
cargo test --manifest-path rust/app/Cargo.toml --locked
cargo clippy --manifest-path rust/app/Cargo.toml --all-targets -- -D warnings
python -m unittest test_rate_limits -v
```

Tests use synthetic credentials and local mocks. Windows is verified locally;
the workflow also checks Linux and macOS when GitHub Actions runs. Android/Termux
and live quest launching require device verification.

The Rust runner runs without Python. The separate `rust/main-rs` crate is a
development helper for comparing six original Python functions; it is not a
runtime dependency. Its 300 recorded cases pass the migration gate. That check
does not establish full application equivalence: the broader migration audit and
`app lift` remain incomplete, so the Python runner is retained.

## Features

- Automatically scans for available quests.
- Auto‑enrolls in new quests (optional).
- Completes supported task types:
  - WATCH_VIDEO / WATCH_VIDEO_ON_MOBILE
  - PLAY_ON_DESKTOP / STREAM_ON_DESKTOP
  - PLAY_ACTIVITY
- Configurable polling and heartbeat intervals.
- Respects rate limits and retries.

## Setup

### Desktop (Windows / Linux / macOS)

1. Clone the repository  
   git clone https://github.com/Mainery-foxxie/Auto-Quest-Discord
   
   cd Auto-Quest-Discord

3. Install dependencies  
   pip install -r requirements.txt

4. Configure  
   Copy config.json.example to config.json and edit it:  
   cp config.json.example config.json  
   Fill in your Discord token in "TOKEN_DISCORD".  
   Adjust other settings as needed (poll interval, auto‑accept, etc.).

   How to get your token:  
   - Open Discord in your browser (or desktop app with dev tools).  
   - Press Ctrl+Shift+I (or F12) to open developer tools.  
   - Go to the Network tab, find any request to discord.com/api/v9/..., look for the Authorization header, and copy its value.  
   - Never share your token with anyone!

5. Run  
   python main.py

### Mobile (Android with Termux)

1. Install Termux,dependencies and extension get token
   Download and install the following APKs (allow installation from unknown sources if needed):

## Termux :
   - Termux: https://f-droid.org/repo/com.termux_1022.apk  
   - Termux:Boot: https://f-droid.org/repo/com.termux.boot_1000.apk (optional, for auto‑start)

## Extension :
   - https://chromewebstore.google.com/detail/discord-get-user-token/accgjfooejbpdchkfpngkjjdekkcbnfd?hl=id
   
   Open Termux and run:  
   - pkg install python-pip
   - pkg install git
   
2. Clone the repository  
   - git clone https://github.com/Mainery-foxxie/Auto-Quest-Discord
   - cd Auto-Quest-Discord

3. Install Python dependencies  
   - pip install requests

4. Configure and how to get ur token

   Download link extension on upper link one you can use `kiwi browser` or another extension browser for mobile
   Go link https://discord.com/channels/@me ``logging ur acc in website``in to extension ``goto the profile`` then open extension is should show click Button get token now do
   
   ``nano config.json``  
   Paste your token into the file (use Ctrl+X+Y+Enter to save and exit).

6. Run  
   - python main.py

   The script will run continuously. To keep it running in the background, you can use tmux or run it with & (e.g., python main.py &).

## Configuration Options

| Option                | Type      | Default | Description |
|-----------------------|-----------|---------|-------------|
| TOKEN_DISCORD         | string    | (none)  | Your Discord user token. |
| POLL_INTERVAL         | integer   | 60      | Seconds between quest scans. |
| HEARTBEAT_INTERVAL    | integer   | 20      | Seconds between heartbeat requests for play/stream tasks. |
| AUTO_ACCEPT           | boolean   | true    | Automatically enroll in new quests. |
| LOG_PROGRESS          | boolean   | true    | Show progress updates (seconds done). |
| DEBUG                 | boolean   | true    | Show detailed debug logs. |

## Disclaimer

- This tool interacts with Discord’s internal API. Use at your own risk.
- Automating quest completion may violate Discord’s Terms of Service.  
- The author is not responsible for any account actions taken by Discord.

## 💬 Discord Server
[Join our Discord](https://discord.gg/BG9bYyK9nA)
