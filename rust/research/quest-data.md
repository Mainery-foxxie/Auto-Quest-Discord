# Quest data interface

Research supplied by the parent session: Discord Stable asset
https://discord.com/assets/web.706b2e7e47d2d23d.js, module 412703 and parser.
The current task enum has no `LAUNCH_*` task. Those names remain representable
as raw data but classify as `Unsupported`.

`ACHIEVEMENT_IN_PLATFORM` classifies as `TaskKind::Launch`. The task's `target`,
`event_name`, `entity_ids`, and `deep_link` stay in `Quest.raw`.
`Quest::launch_target(&self) -> Option<String>` returns the deep link unchanged;
the caller must validate it before opening it and then only monitor server progress.
Opening a link or reaching the numeric target never confirms completion.

`PLAY_ACTIVITY` stays `Heartbeat` for Python parity. It and
`ACHIEVEMENT_IN_ACTIVITY` expose an activity URL using the first valid numeric ID
in the task's `applications`, then `config.application.id` as fallback.
`ACHIEVEMENT_IN_GAME` classifies as `Achievement` and has no invented launch URL.

Task config selection prefers nonempty `taskConfigV2` / `task_config_v2` before
legacy aliases. The original Python task priority precedes the two newly verified
achievement types. Unknown task names retain server key order and their original
spelling; callers must check `kind()` before dispatching.

Other public functions: `task_kind(&str) -> TaskKind`,
`parse_quest(Value) -> Option<Quest>`, `get_task_type(&Value) -> Option<String>`,
`get_quest_name(&Value) -> String`, `get_quest_reward(&Value) -> String`,
`is_enrolled(&Value) -> bool`, and `is_completed(&Value) -> bool`.
Other `Quest` methods: `enrolled() -> bool`, `active(DateTime<Utc>) -> bool`,
`kind() -> TaskKind`, and `refresh_progress(&Value) -> bool` (confirmed completion).

The module performs no network calls, token reads, process launches, or logging.
Progress and target values also represent achievement counts, so callers must not
label them as seconds for achievement or platform launch quests.
