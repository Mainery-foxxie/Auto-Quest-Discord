# Auto Quest mobile

The Android and iOS apps run the existing Rust engine locally. The interface has
token/config import, Start/Stop, active/all quest views, progress, Pause/Resume and
Open Quest. No server or desktop installation is needed at runtime.

The Android release provides separate ARM64 and ARMv7 32-bit debug APKs. Choose
the ARM64 file for current 64-bit phones and ARMv7 for older 32-bit devices.

Credentials are entered on the device and retained in memory for the current
run. The Accounts editor supports multiple account objects, legacy `TOKENS`, and
single `TOKEN_DISCORD` imports. Each account can have its own optional country
code. Mobile connections are direct; global and per-account proxy settings in
imported files are ignored. The app package contains no saved account
configuration. Start the app, enter your own current Discord session tokens (or
import your config), and tap **Start runner**. Token fields are cleared after
starting and after stopping, while account slots remain available for the next
session.

The setup screen exposes every supported runtime setting: scan interval,
heartbeat interval, automatic quest enrollment, supported quest opening,
progress logging, and debug mode. Scan and heartbeat intervals default to 60 and
20 seconds. Imported values are editable and apply on the next start. Discord's
cooldowns still take priority. These settings and credentials are not saved
after closing the app.

**Check connection** only checks whether the account can read the quest list.
Seeing a quest does not establish permission to perform actions on it. If Discord
rejects a quest action with HTTP 401, the runner stops that account and keeps
its last results for reference. Check the quest in the official Discord app.
Other accounts can continue. HTTP 403 indicates access was denied.

The status area shows the last successful list scan for each account. An empty
list after a successful scan means no quests were returned. A failed scan leaves
the previous timestamp in place, so you can tell how old the results are.

The expandable **Debug console** shows recent runner events and Discord rejection
details, including the API status and error code when available. It retains at
most 200 entries in memory on the device; **Clear** removes them. The app does
not save or upload this log, and it excludes credentials, request headers, bodies,
and full quest IDs.

Mobile requests use a minimal profile for ordinary reads and do not perform proxy
lookup or desktop build-number discovery. Heartbeat POSTs add Discord's required
Electron user agent; ordinary GET requests stay without desktop identity headers.
The runner also sends `application_id` for `PLAY_*` tasks and `stream_key` only
for `STREAM_*` tasks. Tokens already revoked by Discord still need to be replaced
with a current session token; email/password login happens in Discord.

Keep the app open. Mobile operating systems may suspend it in the background or
when the screen locks; continuous background operation is not implemented. After
Open Quest switches to Discord or a browser, return to Auto Quest to continue
monitoring. Links use that other app's account and network settings. Gameplay and
accepting invites still take place there. The app requires Discord's server
confirmation before reporting a quest complete.

## Build prerequisites

Use stable Rust 1.94 or later, Node.js 22 or later and the platform tools listed
in [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/). The root
desktop crate retains its own Rust version requirement. JavaScript is limited to
the bundled interface; quest scheduling, network access and validation remain Rust.

From this directory, install the pinned CLI:

```sh
npm ci --no-audit --no-fund
```

## Android APK

Install JDK 17 and the Android SDK command-line tools. Set `JAVA_HOME`,
`ANDROID_HOME`, and `NDK_HOME`; install these SDK packages:

```sh
android --no-metrics sdk install platform-tools
android --no-metrics sdk install platforms/android-37.0
android --no-metrics sdk install build-tools/37.0.0
android --no-metrics sdk install ndk/28.2.13676358
rustup target add aarch64-linux-android
npm run tauri -- android init --ci --skip-targets-install
npm run android:build -- --ci
```

Set `NDK_HOME` to `<ANDROID_HOME>/ndk/28.2.13676358`. The first command may ask
you to accept Android SDK licenses. The generated Gradle project downloads its
own Gradle wrapper. Android 8/API 26 or later on an ARM64 device is required.
The pinned Tauri CLI generates a project targeting SDK 37. With older SDK tools,
use `sdkmanager` with semicolon-separated package names instead, such as
`sdkmanager "platforms;android-37.0" "build-tools;37.0.0" "ndk;28.2.13676358"`.

The development APK is written under
`src-tauri/gen/android/app/build/outputs/apk/`. It is signed with the local Android
debug key for sideloading, not a Play Store release identity. Keep the same key
for installable updates; a build from a different machine may require uninstalling
the old development app first. Do not commit signing keys.

For a store release, configure your own Android signing identity using
[Tauri's Android signing guide](https://v2.tauri.app/distribute/sign/android/).

## iOS IPA

Build on a Mac with full Xcode, its iOS SDK, CocoaPods and XcodeGen:

```sh
brew install cocoapods xcodegen
rustup target add aarch64-apple-ios
npm run tauri -- ios init --ci --skip-targets-install
npm run ios:unsigned -- --ci
```

The unsigned device IPA is written under `src-tauri/gen/apple/build/arm64/`.
An unsigned IPA requires signing with a valid Apple identity and provisioning
profile before installation on an ordinary iPhone. It is not a simulator binary.
For a signed build, configure your team and signing in the generated Xcode project
and run `npm run ios:build`, or archive/export through Xcode. See
[Tauri's iOS signing guide](https://v2.tauri.app/distribute/sign/ios/).

Windows cannot run Xcode or the Tauri iOS commands. The checked-in
`Mobile packages` GitHub Actions workflow runs on pushes to `build/mobile-apk-ipa`
and supports manual dispatch once registered on the default branch. It has a
macOS job for an unsigned IPA and an Android job for a development APK. It does not publish to
stores, upload credentials, or install anything on a device.

Generated platform projects and build products stay ignored. Re-run the official
`android init`/`ios init` command after cloning; the shared Rust sources,
configuration, icons, frontend and lockfiles are checked in.

## Checks

```sh
cargo test --locked --manifest-path ../Cargo.toml
cargo check --locked --manifest-path src-tauri/Cargo.toml
node --check ui/app.js
npm test
```

The second check uses the host's Tauri prerequisites and checks the shared app
code; an Android or iOS build is still required to validate the target platform.
The browser regression uses Playwright with an installed Chrome (`channel: chrome`)
and synthetic Tauri responses; it sends no Discord requests or live credentials.
It also delays old status responses across a successful connection check to verify
that stale login and bridge errors cannot replace the new result.

## Version 0.1.2 downloads

Download the updated APK or unsigned IPA from the
[mobile 0.1.2 release](https://github.com/Mainery-foxxie/Auto-Quest-Discord/releases/tag/mobile-v0.1.2).
The APK retains the signing certificate used for the published 0.1.0 APK so it can
update that installation. The IPA still requires Apple signing and provisioning.
Physical-device installation remains unverified. The login repair was checked
with a real account through read-only requests on Windows; that does not establish
quest progress or native phone behavior.

## Version 0.1.0 build results

The current Windows build produced
`dist/Auto-Quest-0.1.0-android-arm64-debug.apk` (186,764,800 bytes). Its SHA256 is
`E4A7DF806ADDF6594829A9A3C795B5E700CF51EA093042374822FAE8FF9B6C3B`.
The APK signature, 16 KB ZIP alignment, package ID, Android 26 minimum and ARM64
native library were checked. No saved config or signing material is included.

Validation passed 58 engine unit tests, 3 CLI tests, 2 app lifecycle tests,
formatting and Clippy. Synthetic browser checks cover config import, Start/Stop,
filters, Pause/Open and 320/390/768px layouts. No physical device was connected,
so installation, native file selection, external opening and live account behavior
on a phone remain unverified. Generated Tauri/Gradle dependencies report
deprecation warnings; the pinned Gradle 9 build succeeds.

The macOS workflow also produced
`dist/Auto-Quest-0.1.0-ios-arm64-unsigned.ipa` (3,526,358 bytes). Its SHA256 is
`FF4F62EA0D37107729CE277C3608C79327220B6BD288D435C6DA757AEB4CA8EA`.
The bundle ID, version, ZIP integrity, ARM64 device executable and iOS 15 minimum
were checked. It contains no code signature, provisioning profile or saved config.
Apple signing is required before installing it on an ordinary iPhone or iPad.
The verified IPA is also available in the
[GitHub build artifact](https://github.com/Mainery-foxxie/Auto-Quest-Discord/actions/runs/50219843565/artifacts/17191679252).
