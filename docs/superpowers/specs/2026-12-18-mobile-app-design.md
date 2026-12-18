# Auto Quest for Android and iOS

Build a small Tauri 2 application in `mobile/` that uses the existing Rust crate
as its engine. The user requested APK and IPA packages. A single shared shell
avoids maintaining two rewrites of the runner; separate native interfaces add
unnecessary duplication. This is a local runner, not a remote service.

Provide a masked account token input, optional import of an existing JSON config,
Start/Stop, current quest states, pause/resume, and explicit launch controls.
Reuse config validation, default 60-second scans, cooldown deadlines, validated
launch URLs, automatic launch deduplication and server completion semantics.
Expose sanitized view data only; never serialize raw quest payloads or credentials.
Keep credentials in memory and clear input after starting. Bundle no saved config.

Keep the desktop CLI working. Separate its terminal adapter from an embeddable
engine with shared views, input commands and an injected platform URL opener.
Stopping the app task must cancel its account tasks and allow a fresh start.

The first mobile version runs while open. iOS suspends ordinary background apps;
do not claim continuous background automation or bypass OS background limits.
External Discord/browser links use that application's account. Gameplay and invite
acceptance retain the existing application's behavior.

Build an Android ARM64 development APK on Windows. Generate iOS projects with the
official Tauri CLI on macOS, archive without signing and produce an unsigned IPA
in a manual CI workflow; a signed installable IPA needs a Mac/Xcode and the user's
signing setup. No App Store upload, remote build, or source publication is implied.
Report missing artifacts precisely rather than fabricating an IPA on Windows.

Check existing Rust tests, session lifecycle and credential-safe snapshots, the
Tauri crate, the touch UI, APK structure/signature and the build instructions.
Preserve all existing uncommitted launcher work and private configuration.
