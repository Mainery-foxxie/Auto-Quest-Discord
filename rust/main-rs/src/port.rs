//! The Rust port of `main.py`.
//!
//! Characterization of the original pure Python helpers, independent of the new runtime.

#![forbid(unsafe_code)]

/// Port of `get_task_config` (`main.py:853`).
pub fn get_task_config(quest: serde_json::Value) -> Result<Option<serde_json::Value>, String> {
    let quest = object(&quest)?;
    let empty = serde_json::json!({});
    alias(
        quest.get("config").unwrap_or(&empty),
        &[
            "taskConfig",
            "task_config",
            "taskConfigV2",
            "task_config_v2",
        ],
    )
}

/// Port of `get_quest_name` (`main.py:857`).
pub fn get_quest_name(quest: serde_json::Value) -> Result<String, String> {
    let quest = object(&quest)?;
    let empty = serde_json::json!({});
    let cfg = object(quest.get("config").unwrap_or(&empty))?;
    let messages = object(cfg.get("messages").unwrap_or(&empty))?;
    for key in [
        "questName",
        "quest_name",
        "gameTitle",
        "game_title",
        "title",
    ] {
        if let Some(value) = messages.get(key).filter(|v| truthy(v)) {
            return value
                .as_str()
                .map(|v| v.trim().to_owned())
                .ok_or_else(|| "AttributeError: value has no strip method".into());
        }
    }
    if let Some(name) = object(cfg.get("application").unwrap_or(&empty))?
        .get("name")
        .filter(|v| truthy(v))
    {
        return name
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "TypeError: result is not a string".into());
    }
    let id = quest.get("id").map_or_else(|| "?".into(), python_string);
    Ok(format!("Quest#{id}"))
}

/// Port of `get_user_status` (`main.py:999`).
pub fn get_user_status(quest: serde_json::Value) -> Result<serde_json::Value, String> {
    Ok(alias(&quest, &["userStatus", "user_status"])?
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({})))
}

/// Port of `is_enrolled` (`main.py:1016`).
pub fn is_enrolled(quest: serde_json::Value) -> Result<bool, String> {
    Ok(
        alias(&get_user_status(quest)?, &["enrolledAt", "enrolled_at"])?
            .is_some_and(|v| truthy(&v)),
    )
}

/// Port of `is_completed` (`main.py:1019`).
pub fn is_completed(quest: serde_json::Value) -> Result<bool, String> {
    Ok(
        alias(&get_user_status(quest)?, &["completedAt", "completed_at"])?
            .is_some_and(|v| truthy(&v)),
    )
}

/// Port of `get_task_type` (`main.py:1022`).
pub fn get_task_type(quest: serde_json::Value) -> Result<Option<String>, String> {
    let Some(cfg) = get_task_config(quest)?.filter(truthy) else {
        return Ok(None);
    };
    let Some(tasks) = cfg.get("tasks") else {
        return Ok(None);
    };
    let tasks = object(tasks)?;
    for task in [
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
    ] {
        if tasks.get(task).is_some_and(|v| !v.is_null()) {
            return Ok(Some(task.into()));
        }
    }
    Ok(None)
}

fn object(
    value: &serde_json::Value,
) -> Result<&serde_json::Map<String, serde_json::Value>, String> {
    value
        .as_object()
        .ok_or_else(|| "AttributeError: value has no get method".into())
}

fn alias(value: &serde_json::Value, keys: &[&str]) -> Result<Option<serde_json::Value>, String> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Object(map) => Ok(keys
            .iter()
            .find_map(|key| map.get(*key))
            .filter(|v| !v.is_null())
            .cloned()),
        serde_json::Value::String(_) | serde_json::Value::Array(_) => Ok(None),
        _ => Err("TypeError: value is not iterable".into()),
    }
}

fn truthy(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(v) => *v,
        serde_json::Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        serde_json::Value::String(v) => !v.is_empty(),
        serde_json::Value::Array(v) => !v.is_empty(),
        serde_json::Value::Object(v) => !v.is_empty(),
    }
}

fn python_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Null => "None".into(),
        serde_json::Value::Bool(v) => if *v { "True" } else { "False" }.into(),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_alias_precedence_and_task_priority() {
        let quest = json!({"config":{"task_config":{"tasks":{"PLAY_ON_DESKTOP":{"target":60},"WATCH_VIDEO":{}}}}});
        assert_eq!(
            get_task_type(quest).unwrap().as_deref(),
            Some("WATCH_VIDEO")
        );
        let quest = json!({"userStatus":null,"user_status":{"enrolled_at":"older-alias"}});
        assert!(!is_enrolled(quest).unwrap());
        assert!(get_quest_name(json!(true)).is_err());
    }
}
