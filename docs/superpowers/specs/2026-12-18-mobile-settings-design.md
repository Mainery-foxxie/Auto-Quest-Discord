# Mobile settings and connection recovery

The user approved “Settings + fix”: Show token, Check connection, scan/heartbeat
settings, clearer authentication errors, correct stopped quest state, and rebuilt
APK/IPA packages on GitHub. The screenshot shows a stopped runner reporting a
rejected login while retaining an active quest count. Its HTTP status is unknown.

## Approach

Extend the existing single-screen Tauri app and shared Rust runner. Keep native
form controls, current styling, config import and memory-only credentials. A
full account manager adds unnecessary state; error text alone leaves users unable
to check their configuration or adjust the runner's existing timing settings.

Add a Show token toggle and an explicit Check connection button. The latter uses
the same token/proxy configuration as Start, reads the account and quest endpoints,
and reports safe results per account without enrolling, launching or progressing
quests. Check and Start cannot overlap. Checking preserves entered credentials;
starting clears them as before. Do not echo tokens, raw responses or proxy URLs.

Put existing enrollment/auto-open options and scan/heartbeat interval fields in a
Settings disclosure. Use 60/20 seconds by default and retain imported values. The
same Rust config validator remains authoritative. Session text shows the selected
intervals; server cooldowns still take priority. Settings apply on the next start.

Differentiate HTTP 401 (authentication rejected) from HTTP 403 (access denied)
where login is checked. Preserve valid-account behavior for quest-specific
restrictions. After stopping or losing an account worker, label its rows as saved
results, expose no runnable controls, and avoid counting them as actively running.

## Scope and proof

Touches shared runner diagnostics/errors/snapshots, Tauri commands/session tests,
mobile HTML/JS/CSS and browser regressions, mobile version/build documentation and
GitHub packages. Keep desktop scheduling, cooldowns, completion authority and
private config unchanged. Test with local HTTP fixtures and a mocked app bridge;
do not use live account credentials or replay quests. Verify target builds and
release checksums. Physical-device behavior remains outside the available proof.
