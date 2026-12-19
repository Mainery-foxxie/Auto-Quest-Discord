//! Quest data helpers. Enable serde_json's `preserve_order` feature for server key order.

use chrono::{DateTime, Utc};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Quest {
    pub raw: Value,
    pub id: String,
    pub name: String,
    pub reward: String,
    pub task: String,
    pub target: f64,
    pub progress: f64,
    pub enrolled_at: Option<DateTime<Utc>>,
    pub completed: bool,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskKind {
    Video,
    Heartbeat,
    Launch,
    Achievement,
    Unsupported,
}

const KNOWN_TASKS: &[&str] = &[
    "WATCH_VIDEO",
    "PLAY_ON_DESKTOP",
    "STREAM_ON_DESKTOP",
    "PLAY_ACTIVITY",
    "WATCH_VIDEO_ON_MOBILE",
    "PLAY_ON_MOBILE",
    "WATCH_VIDEO_ON_DESKTOP",
    "ACHIEVEMENT_IN_ACTIVITY",
    "PLAY_ON_PLAYSTATION",
    "PLAY_ON_XBOX",
    "ACHIEVEMENT_IN_PLATFORM",
    "ACHIEVEMENT_IN_GAME",
];

pub fn task_kind(task: &str) -> TaskKind {
    let task = task.to_ascii_uppercase();
    if task.starts_with("WATCH_VIDEO") {
        TaskKind::Video
    } else if task == "ACHIEVEMENT_IN_PLATFORM" {
        TaskKind::Launch
    } else if task.starts_with("ACHIEVEMENT") {
        TaskKind::Achievement
    } else if task.starts_with("PLAY_") || task.starts_with("STREAM_") {
        TaskKind::Heartbeat
    } else {
        TaskKind::Unsupported
    }
}

fn field<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| value.get(*key))
}

fn task_config(quest: &Value) -> Option<&Value> {
    [
        "taskConfigV2",
        "task_config_v2",
        "taskConfig",
        "task_config",
    ]
    .iter()
    .filter_map(|key| quest["config"].get(*key))
    .find(|config| {
        config["tasks"]
            .as_object()
            .is_some_and(|tasks| tasks.values().any(|task| !task.is_null()))
    })
}

fn user_status(quest: &Value) -> Option<&Value> {
    field(quest, &["userStatus", "user_status"]).filter(|status| status.is_object())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|value| !value.is_empty())
}

fn datetime(value: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|date| date.with_timezone(&Utc))
}

fn positive_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|value| value.is_finite() && *value > 0.0)
}

fn server_progress(status: &Value, task: &str) -> Option<f64> {
    status["progress"][task]["value"]
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn completion_reported(status: &Value) -> bool {
    field(status, &["completedAt", "completed_at"]).is_some_and(truthy)
}

fn application_id(application: &Value) -> Option<String> {
    match &application["id"] {
        Value::String(id) if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) => {
            Some(id.clone())
        }
        Value::Number(id) if id.is_u64() => Some(id.to_string()),
        _ => None,
    }
}

pub fn get_task_type(quest: &Value) -> Option<String> {
    let tasks = task_config(quest)?["tasks"].as_object()?;
    for task in KNOWN_TASKS {
        if tasks.get(*task).is_some_and(|value| !value.is_null()) {
            return Some((*task).to_owned());
        }
    }
    tasks
        .iter()
        .find(|(task, value)| !value.is_null() && task_kind(task) != TaskKind::Unsupported)
        .or_else(|| tasks.iter().find(|(_, value)| !value.is_null()))
        .map(|(task, _)| task.clone())
}

pub fn get_quest_name(quest: &Value) -> String {
    let config = &quest["config"];
    for key in [
        "questName",
        "quest_name",
        "gameTitle",
        "game_title",
        "title",
    ] {
        if let Some(name) = text(&config["messages"][key]) {
            return name.trim().to_owned();
        }
    }
    if let Some(name) = text(&config["application"]["name"]) {
        return name.to_owned();
    }
    let id = quest.get("id").map_or_else(
        || "?".to_owned(),
        |id| id.as_str().map_or_else(|| id.to_string(), str::to_owned),
    );
    format!("Quest#{id}")
}

fn amount_label(value: &Value) -> Option<String> {
    let amount = positive_number(value)?;
    Some(value.as_u64().map_or_else(
        || format!("{:.0}", amount.trunc()),
        |amount| amount.to_string(),
    ))
}

fn orb_label(item: &Value) -> Option<String> {
    let amount = ["amount", "quantity", "count", "value"]
        .iter()
        .map(|key| &item[*key])
        .find(|value| positive_number(value).is_some())?;
    let reward_type = text(&item["type"])
        .or_else(|| text(&item["currency"]))
        .map_or_else(String::new, str::to_uppercase);
    let is_orb = ["ORB", "DISCORD_PRODUCT", "CREDIT", "COIN", "TOKEN"]
        .iter()
        .any(|kind| reward_type.contains(kind));
    if is_orb || amount.as_f64().is_some_and(|amount| amount >= 100.0) {
        Some(format!("{} Discord Orbs", amount_label(amount)?))
    } else {
        None
    }
}

fn item_name(item: &Value) -> Option<String> {
    ["name", "name_with_article", "nameWithArticle"]
        .iter()
        .find_map(|key| text(&item["messages"][*key]))
        .map(|name| name.trim().to_owned())
}

const REWARD_NAME_KEYS: &[&str] = &[
    "rewardDescription",
    "reward_description",
    "rewardTitle",
    "reward_title",
    "rewardName",
    "reward_name",
    "prizeDescription",
    "prize_title",
    "displayName",
    "display_name",
    "item_name",
    "itemName",
    "label",
];
const REWARD_CONTAINERS: &[&str] = &[
    "reward",
    "rewards",
    "rewardItems",
    "reward_items",
    "prize",
    "prizes",
    "items",
    "entitlements",
];
const APP_KEYS: &[&str] = &[
    "application",
    "app",
    "game",
    "publisher",
    "developer",
    "guild",
];

fn walk_for_reward(value: &Value, depth: usize) -> Option<String> {
    if depth > 6 {
        return None;
    }
    match value {
        Value::Object(object) => {
            if let Some(label) = orb_label(value) {
                return Some(label);
            }
            for (key, value) in object {
                if let Some(name) = value.as_str().filter(|name| {
                    REWARD_NAME_KEYS.contains(&key.as_str()) && !name.trim().is_empty()
                }) {
                    return Some(name.trim().to_owned());
                }
            }
            for (_, value) in object
                .iter()
                .filter(|(key, _)| REWARD_CONTAINERS.contains(&key.as_str()))
            {
                if let Some(label) = walk_for_reward(value, depth + 1) {
                    return Some(label);
                }
            }
            for (_, value) in object.iter().filter(|(key, _)| {
                !REWARD_CONTAINERS.contains(&key.as_str()) && !APP_KEYS.contains(&key.as_str())
            }) {
                if let Some(label) = walk_for_reward(value, depth + 1) {
                    return Some(label);
                }
            }
            None
        }
        Value::Array(items) => items
            .iter()
            .take(5)
            .find_map(|item| walk_for_reward(item, depth + 1)),
        _ => None,
    }
}

pub fn get_quest_reward(quest: &Value) -> String {
    let config = &quest["config"];
    let rewards_config =
        field(config, &["rewards_config", "rewardsConfig"]).map_or(&Value::Null, |value| value);
    if let Some(item) = rewards_config["rewards"]
        .as_array()
        .and_then(|items| items.first())
        .filter(|item| item.is_object())
    {
        if let Some(name) = item_name(item) {
            return name;
        }
        if let Some(quantity) = [
            "orb_quantity",
            "orbQuantity",
            "premium_orb_quantity",
            "premiumOrbQuantity",
        ]
        .iter()
        .find_map(|key| item.get(*key).filter(|value| truthy(value)))
        .and_then(amount_label)
        {
            return format!("{quantity} Orbs");
        }
    }
    for key in ["rewardItems", "reward_items", "rewards", "prize", "prizes"] {
        let Some(item) = config[key].as_array().and_then(|items| items.first()) else {
            continue;
        };
        if let Some(name) = text(item).filter(|name| !name.trim().is_empty()) {
            return name.trim().to_owned();
        }
        if let Some(name) = item_name(item).or_else(|| orb_label(item)) {
            return name;
        }
        for key in [
            "label",
            "item_name",
            "itemName",
            "displayName",
            "display_name",
        ] {
            if let Some(name) = text(&item[key]) {
                return name.trim().to_owned();
            }
        }
    }
    for key in &REWARD_NAME_KEYS[..6] {
        if let Some(name) = text(&config["messages"][*key]) {
            return name.trim().to_owned();
        }
    }
    match walk_for_reward(rewards_config, 0)
        .or_else(|| walk_for_reward(config, 0))
        .filter(|label| label.chars().count() < 80)
    {
        Some(label) => label,
        None => "—".to_owned(),
    }
}

pub fn is_enrolled(quest: &Value) -> bool {
    user_status(quest)
        .and_then(|status| field(status, &["enrolledAt", "enrolled_at"]))
        .is_some_and(truthy)
}

pub fn is_completed(quest: &Value) -> bool {
    user_status(quest).is_some_and(completion_reported)
}

pub fn parse_quest(raw: Value) -> Option<Quest> {
    let id = match &raw["id"] {
        Value::String(id) => id.clone(),
        Value::Number(id) if id.is_u64() => id.to_string(),
        _ => return None,
    };
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    let task = get_task_type(&raw)?;
    let task_data = task_config(&raw)?["tasks"][&task].as_object()?;
    let target = match task_data.get("target") {
        None | Some(Value::Null)
            if matches!(task_kind(&task), TaskKind::Launch | TaskKind::Achievement) =>
        {
            1.0
        }
        Some(value) => positive_number(value)?,
        None => return None,
    };
    let status = user_status(&raw).map_or(&Value::Null, |status| status);
    Some(Quest {
        id,
        name: get_quest_name(&raw),
        reward: get_quest_reward(&raw),
        target,
        progress: server_progress(status, &task).unwrap_or_default(),
        enrolled_at: field(status, &["enrolledAt", "enrolled_at"]).and_then(datetime),
        completed: is_completed(&raw),
        expires_at: field(&raw["config"], &["expiresAt", "expires_at"]).and_then(datetime),
        task,
        raw,
    })
}

impl Quest {
    pub fn enrolled(&self) -> bool {
        self.enrolled_at.is_some()
    }

    /// An unfinished quest remains active until its expiry, including before enrollment.
    pub fn active(&self, now: DateTime<Utc>) -> bool {
        !self.completed && self.expires_at.is_none_or(|expires| expires > now)
    }

    pub fn kind(&self) -> TaskKind {
        task_kind(&self.task)
    }

    pub(crate) fn application_id(&self) -> Option<String> {
        let task = &task_config(&self.raw)?["tasks"][&self.task];
        task["applications"]
            .as_array()
            .and_then(|apps| apps.iter().find_map(application_id))
            .or_else(|| application_id(&self.raw["config"]["application"]))
    }

    /// Return launch data only; the launcher must validate URLs before opening.
    pub fn launch_target(&self) -> Option<String> {
        let task = &task_config(&self.raw)?["tasks"][&self.task];
        match self.task.to_ascii_uppercase().as_str() {
            "ACHIEVEMENT_IN_PLATFORM" => field(task, &["deep_link", "deepLink"])
                .and_then(text)
                .filter(|link| !link.trim().is_empty())
                .map(str::to_owned),
            "PLAY_ACTIVITY" | "ACHIEVEMENT_IN_ACTIVITY" => task["applications"]
                .as_array()
                .and_then(|apps| apps.iter().find_map(application_id))
                .or_else(|| application_id(&self.raw["config"]["application"]))
                .map(|id| format!("https://discord.com/activities/{id}")),
            _ => field(&self.raw["config"], &["cta_config", "ctaConfig"])
                .and_then(|cta| text(&cta["link"]))
                .or_else(|| text(&self.raw["config"]["application"]["link"]))
                .map(str::to_owned),
        }
    }

    /// Apply only server-reported values and return whether completion has been confirmed.
    pub fn refresh_progress(&mut self, response: &Value) -> bool {
        let status = response
            .get("quest_user_status")
            .filter(|value| value.is_object())
            .or_else(|| user_status(response))
            .unwrap_or(response);
        if let Some(progress) =
            server_progress(status, &self.task).or_else(|| server_progress(response, &self.task))
        {
            self.progress = progress;
        }
        self.completed |= completion_reported(status) || completion_reported(response);
        self.completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(task: &str, target: Value) -> Value {
        let mut raw = json!({"id": "quest_123-test", "config": {"taskConfig": {"tasks": {}}}});
        raw["config"]["taskConfig"]["tasks"][task] = json!({"target": target});
        raw
    }

    #[test]
    fn parses_task_config_and_status_aliases() {
        for config_key in [
            "taskConfig",
            "task_config",
            "taskConfigV2",
            "task_config_v2",
        ] {
            for (status_key, enrolled_key, completed_key, expires_key) in [
                ("userStatus", "enrolledAt", "completedAt", "expiresAt"),
                ("user_status", "enrolled_at", "completed_at", "expires_at"),
            ] {
                let mut raw = json!({"id": "quest_123-test", "config": {"messages": {"questName": "  星の冒険  "}}});
                raw["config"][config_key] = json!({"tasks": {"WATCH_VIDEO": {"target": 120}}});
                raw["config"][expires_key] = json!("2026-12-17T12:00:00Z");
                raw[status_key] = json!({"progress": {"WATCH_VIDEO": {"value": 12.5}}});
                raw[status_key][enrolled_key] = json!("2026-12-16T08:30:00+02:00");
                raw[status_key][completed_key] = Value::Null;
                let quest = parse_quest(raw).expect("valid quest");
                assert_eq!(quest.name, "星の冒険");
                assert_eq!((quest.target, quest.progress), (120.0, 12.5));
                assert_eq!(quest.kind(), TaskKind::Video);
                assert!(quest.enrolled());
                assert!(!quest.completed);
                assert_eq!(
                    quest.enrolled_at.expect("enrollment").to_rfc3339(),
                    "2026-12-16T06:30:00+00:00"
                );
                assert!(quest.expires_at.is_some());
            }
        }
    }

    #[test]
    fn classifies_variants_without_routing_unknown_tasks_to_heartbeat() {
        for (task, expected) in [
            ("watch_video_on_console", TaskKind::Video),
            ("PLAY_ON_SWITCH", TaskKind::Heartbeat),
            ("STREAM_ON_MOBILE", TaskKind::Heartbeat),
            ("PLAY_ACTIVITY", TaskKind::Heartbeat),
            ("LAUNCH_ACTIVITY", TaskKind::Unsupported),
            ("LAUNCH_GAME_ON_DESKTOP", TaskKind::Unsupported),
            ("ACHIEVEMENT_IN_PLATFORM", TaskKind::Launch),
            ("ACHIEVEMENT_IN_GAME", TaskKind::Achievement),
            ("ACHIEVEMENT_IN_NEW_ACTIVITY", TaskKind::Achievement),
            ("UNKNOWN", TaskKind::Unsupported),
            ("NOT_WATCH_VIDEO", TaskKind::Unsupported),
            ("", TaskKind::Unsupported),
        ] {
            assert_eq!(task_kind(task), expected, "{task}");
        }
    }

    #[test]
    fn task_selection_keeps_python_priority_and_server_fallback_order() {
        let mut raw: Value = serde_json::from_str(r#"{"config":{"taskConfig":{"tasks":{"ZZZ_UNKNOWN":{},"AAA_UNKNOWN":{},"LAUNCH_ACTIVITY":{},"ACHIEVEMENT_IN_PLATFORM":{},"PLAY_ON_XBOX":{},"WATCH_VIDEO":{}}}}}"#).expect("fixture");
        assert_eq!(get_task_type(&raw).as_deref(), Some("WATCH_VIDEO"));
        let tasks = raw["config"]["taskConfig"]["tasks"]
            .as_object_mut()
            .expect("tasks");
        tasks.insert("WATCH_VIDEO".to_owned(), Value::Null);
        tasks.insert("PLAY_ON_XBOX".to_owned(), Value::Null);
        assert_eq!(
            get_task_type(&raw).as_deref(),
            Some("ACHIEVEMENT_IN_PLATFORM")
        );
        raw["config"]["taskConfig"]["tasks"]["ACHIEVEMENT_IN_PLATFORM"] = Value::Null;
        assert_eq!(get_task_type(&raw).as_deref(), Some("ZZZ_UNKNOWN"));
        assert_eq!(get_task_type(&json!({})), None);
    }

    #[test]
    fn prefers_nonempty_v2_task_config_and_falls_back_to_legacy() {
        for v2_key in ["taskConfigV2", "task_config_v2"] {
            let mut raw = fixture("WATCH_VIDEO", json!(120));
            for empty in [
                Value::Null,
                json!({}),
                json!({"tasks": {}}),
                json!({"tasks": {"WATCH_VIDEO": null}}),
            ] {
                raw["config"][v2_key] = empty;
                assert_eq!(get_task_type(&raw).as_deref(), Some("WATCH_VIDEO"));
            }
            raw["config"][v2_key] = json!({"tasks": {"ACHIEVEMENT_IN_PLATFORM": {"target": 2}}});
            let quest = parse_quest(raw.clone()).expect("V2 quest");
            assert_eq!(quest.task, "ACHIEVEMENT_IN_PLATFORM");
            assert_eq!(quest.target, 2.0);
            raw["config"]["taskConfig"] = Value::Null;
            assert_eq!(
                get_task_type(&raw).as_deref(),
                Some("ACHIEVEMENT_IN_PLATFORM")
            );
        }
    }

    #[test]
    fn validates_ids_and_targets_and_defaults_only_counted_tasks() {
        for task in [
            "ACHIEVEMENT_IN_PLATFORM",
            "ACHIEVEMENT_IN_GAME",
            "ACHIEVEMENT_IN_ACTIVITY",
        ] {
            let mut raw = fixture(task, Value::Null);
            raw["config"]["taskConfig"]["tasks"][task]
                .as_object_mut()
                .expect("task")
                .remove("target");
            assert_eq!(parse_quest(raw).expect("default target").target, 1.0);
            assert!(parse_quest(fixture(task, json!(0))).is_none());
        }
        for task in ["LAUNCH_ACTIVITY", "LAUNCH_GAME"] {
            assert!(parse_quest(fixture(task, Value::Null)).is_none());
            assert_eq!(
                parse_quest(fixture(task, json!(1)))
                    .expect("unknown task data")
                    .kind(),
                TaskKind::Unsupported
            );
        }
        for target in [
            Value::Null,
            json!(0),
            json!(-1),
            json!("NaN"),
            json!("Infinity"),
            json!("120"),
            json!(true),
        ] {
            assert!(parse_quest(fixture("WATCH_VIDEO", target)).is_none());
        }
        for id in ["", "../123", "a/b", "a\\b", "a?b", "a%2fb", "星"] {
            let mut raw = fixture("WATCH_VIDEO", json!(120));
            raw["id"] = json!(id);
            assert!(parse_quest(raw).is_none(), "{id}");
        }
        let mut raw = fixture("UNKNOWN", json!(2));
        raw["id"] = json!(123);
        let quest = parse_quest(raw).expect("numeric ID and unsupported task are representable");
        assert_eq!(quest.id, "123");
        assert_eq!(quest.kind(), TaskKind::Unsupported);
    }

    #[test]
    fn name_and_reward_priorities_match_python_helpers() {
        assert_eq!(get_quest_name(&json!({})), "Quest#?");
        assert_eq!(
            get_quest_name(&json!({"id": "12", "config": {"application": {"name": "Game"}}})),
            "Game"
        );
        assert_eq!(
            get_quest_name(
                &json!({"config": {"messages": {"questName": " First ", "quest_name": "Second"}}})
            ),
            "First"
        );
        for (config, expected) in [
            (
                json!({"rewards_config": {"rewards": [{"messages": {"name": " 龍の帽子 "}, "orb_quantity": 300}]}, "messages": {"rewardName": "Other"}}),
                "龍の帽子",
            ),
            (
                json!({"rewards_config": {"rewards": [{"orb_quantity": 0, "premium_orb_quantity": 250.9}]}}),
                "250 Orbs",
            ),
            (
                json!({"rewardItems": [{"amount": 500, "type": "DISCORD_PRODUCT"}]}),
                "500 Discord Orbs",
            ),
            (json!({"reward_items": ["  A prize  "]}), "A prize"),
            (
                json!({"messages": {"reward_description": "限定アイテム"}}),
                "限定アイテム",
            ),
            (
                json!({"application": {"label": "Wrong"}, "nested": {"label": "Right"}}),
                "Right",
            ),
            (json!({}), "—"),
        ] {
            assert_eq!(get_quest_reward(&json!({"config": config})), expected);
        }
    }

    #[test]
    fn reward_fallback_counts_unicode_characters_and_preserves_field_order() {
        let label = "界".repeat(40);
        assert_eq!(
            get_quest_reward(&json!({"config": {"nested": {"label": label}}})),
            label
        );
        assert_eq!(
            get_quest_reward(&json!({"config": {"nested": {"label": "界".repeat(80)}}})),
            "—"
        );
        let raw = serde_json::from_str(
            r#"{"config":{"nested":{"reward_name":"First","displayName":"Second"}}}"#,
        )
        .expect("fixture");
        assert_eq!(get_quest_reward(&raw), "First");
    }

    #[test]
    fn active_excludes_expired_and_server_completed_quests() {
        let now = datetime(&json!("2026-12-16T12:00:00Z")).expect("now");
        let mut raw = fixture("WATCH_VIDEO", json!(120));
        assert!(parse_quest(raw.clone()).expect("quest").active(now));
        for expiry in ["2026-12-15T12:00:00Z", "2026-12-16T12:00:00Z"] {
            raw["config"]["expiresAt"] = json!(expiry);
            assert!(!parse_quest(raw.clone()).expect("expired quest").active(now));
        }
        raw["config"]["expiresAt"] = json!("2026-12-17T12:00:00Z");
        assert!(parse_quest(raw.clone()).expect("quest").active(now));
        raw["userStatus"] = json!({"completedAt": "2026-12-16T11:00:00Z"});
        assert!(is_completed(&raw));
        assert!(!parse_quest(raw).expect("completed quest").active(now));
    }

    #[test]
    fn progress_requires_server_values_and_completion_requires_confirmation() {
        let mut raw = fixture("WATCH_VIDEO", json!(120));
        raw["user_status"] = json!({"progress": {"WATCH_VIDEO": {"value": 20}}});
        let mut quest = parse_quest(raw).expect("quest");
        for response in [
            json!({}),
            json!({"timestamp": 120}),
            json!({"progress": {"WATCH_VIDEO": {"value": null}}}),
            json!({"progress": {"WATCH_VIDEO": {"value": -1}}}),
        ] {
            assert!(!quest.refresh_progress(&response));
            assert_eq!(quest.progress, 20.0);
        }
        assert!(!quest.refresh_progress(&json!({"progress": {"WATCH_VIDEO": {"value": 150}}})));
        assert_eq!(quest.progress, 150.0);
        assert!(!quest.completed);
        assert!(!quest.refresh_progress(
            &json!({"userStatus": {"progress": {"WATCH_VIDEO": {"value": 30.5}}}})
        ));
        assert_eq!(quest.progress, 30.5);
        assert!(
            quest.refresh_progress(
                &json!({"user_status": {"completed_at": "2026-12-16T12:00:00Z"}})
            )
        );
        assert!(quest.refresh_progress(&json!({"completedAt": null})));
        let mut counted =
            parse_quest(fixture("ACHIEVEMENT_IN_ACTIVITY", json!(1))).expect("achievement");
        assert!(
            !counted
                .refresh_progress(&json!({"progress": {"ACHIEVEMENT_IN_ACTIVITY": {"value": 1}}}))
        );
        assert!(counted.refresh_progress(&json!({"completedAt": "2026-12-16T12:00:00Z"})));
    }

    #[test]
    fn platform_launch_preserves_deep_link_and_only_observes_server_completion() {
        let link = "game-example://launch/entity?name=星";
        let mut raw = fixture("ACHIEVEMENT_IN_PLATFORM", json!(1));
        raw["config"]["taskConfig"]["tasks"]["ACHIEVEMENT_IN_PLATFORM"] = json!({
            "target": 1,
            "event_name": "launch",
            "entity_ids": ["entity-1"],
            "deep_link": link,
        });
        let mut quest = parse_quest(raw).expect("platform quest");
        assert_eq!(quest.launch_target().as_deref(), Some(link));
        assert_eq!(quest.kind(), TaskKind::Launch);
        assert_eq!(
            quest.raw["config"]["taskConfig"]["tasks"]["ACHIEVEMENT_IN_PLATFORM"]["entity_ids"],
            json!(["entity-1"])
        );
        assert!(
            !quest
                .refresh_progress(&json!({"progress": {"ACHIEVEMENT_IN_PLATFORM": {"value": 1}}}))
        );
        assert!(quest.refresh_progress(&json!({"completed_at": "2026-12-16T12:00:00Z"})));
        quest.raw["config"]["taskConfig"]["tasks"]["ACHIEVEMENT_IN_PLATFORM"]["deep_link"] =
            Value::Null;
        assert_eq!(quest.launch_target(), None);
    }

    #[test]
    fn desktop_launch_uses_quest_cta_then_application_link() {
        let mut raw = fixture("PLAY_ON_DESKTOP", json!(900));
        raw["config"]["cta_config"] =
            json!({"link":"https://games.example/play?source=discord","button_label":"Play Now"});
        raw["config"]["application"] =
            json!({"id":"123", "link":"https://store.steampowered.com/app/123/"});
        let quest = parse_quest(raw.clone()).expect("desktop quest");
        assert_eq!(
            quest.launch_target().as_deref(),
            Some("https://games.example/play?source=discord")
        );
        assert!(!quest.completed);
        raw["config"]["cta_config"]["link"] = Value::Null;
        assert_eq!(
            parse_quest(raw)
                .expect("desktop quest")
                .launch_target()
                .as_deref(),
            Some("https://store.steampowered.com/app/123/")
        );
    }

    #[test]
    fn other_task_types_fall_back_to_quest_cta_link() {
        for task in [
            "WATCH_VIDEO",
            "WATCH_VIDEO_ON_MOBILE",
            "PLAY_ON_XBOX",
            "PLAY_ON_PLAYSTATION",
            "PLAY_ON_MOBILE",
        ] {
            let mut raw = fixture(task, json!(900));
            raw["config"]["cta_config"] = json!({"link":"https://games.example/play?source=discord","button_label":"Play Now"});
            assert_eq!(
                parse_quest(raw)
                    .expect("quest with CTA")
                    .launch_target()
                    .as_deref(),
                Some("https://games.example/play?source=discord"),
                "{task}"
            );
        }
    }

    #[test]
    fn activity_launch_uses_task_application_before_config_and_requires_numeric_id() {
        for task in ["PLAY_ACTIVITY", "ACHIEVEMENT_IN_ACTIVITY"] {
            let mut raw = fixture(task, json!(120));
            raw["config"]["application"] = json!({"id": "999"});
            raw["config"]["taskConfig"]["tasks"][task]["applications"] = json!([{"id": "123"}]);
            assert_eq!(
                parse_quest(raw.clone())
                    .expect("activity")
                    .launch_target()
                    .as_deref(),
                Some("https://discord.com/activities/123")
            );
            for apps in [json!([]), json!([{"id": "../123"}]), Value::Null] {
                raw["config"]["taskConfig"]["tasks"][task]["applications"] = apps;
                assert_eq!(
                    parse_quest(raw.clone())
                        .expect("activity")
                        .launch_target()
                        .as_deref(),
                    Some("https://discord.com/activities/999")
                );
            }
            raw["config"]["application"]["id"] = json!("999?redirect=elsewhere");
            assert_eq!(
                parse_quest(raw.clone()).expect("activity").launch_target(),
                None
            );
            raw["config"]["taskConfig"]["tasks"][task]["applications"] = json!([{"id": 456}]);
            assert_eq!(
                parse_quest(raw)
                    .expect("activity")
                    .launch_target()
                    .as_deref(),
                Some("https://discord.com/activities/456")
            );
        }
        assert_eq!(
            parse_quest(fixture("LAUNCH_ACTIVITY", json!(1)))
                .expect("unknown launch")
                .launch_target(),
            None
        );
        assert_eq!(
            parse_quest(fixture("ACHIEVEMENT_IN_GAME", json!(1)))
                .expect("game achievement")
                .launch_target(),
            None
        );
    }
}
