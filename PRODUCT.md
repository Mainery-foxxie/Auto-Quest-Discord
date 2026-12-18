# Auto Quest mobile

Auto Quest is an existing Rust Discord quest runner. The requested new deliverables
are an Android APK and an iOS IPA. It serves the account owner who wants to start
the existing runner and inspect its status on a phone. Preserve existing CLI
behavior and private desktop configuration.

The mobile surface operates the runner: masked token or config import, explicit
Start/Stop, quest progress, Pause/Resume, and Open Quest. Show server completion,
expired and blocked states honestly. Keep mobile credentials in memory; do not
include user accounts in packages. There is no remote server or analytics.

Platform: adaptive Android/iOS using a shared Tauri shell and the existing Rust
engine. First release runs while open; background scheduling is not guaranteed.
An installable iOS build requires Apple signing and macOS/Xcode.

Design assumptions chosen for this packaging request: restrained utility screen,
system type, daylight-readable surfaces, large touch controls, a clear running
state and one visible primary action. There is no existing visual brand to retain.
