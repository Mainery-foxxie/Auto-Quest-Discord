use auto_quest::runner::{clear_logs, log, recent_logs};

#[test]
fn console_evicts_old_entries_redacts_fields_and_clears() {
    clear_logs();
    for index in 0..205 {
        log("Account 1", &format!("Event {index}"));
    }
    let entries = recent_logs();
    assert_eq!(entries.len(), 200);
    assert_eq!(entries[0].message, "Event 5");
    assert_eq!(entries[199].message, "Event 204");
    clear_logs();
    assert!(recent_logs().is_empty());

    let token = format!("{}.{}.{}", "A".repeat(24), "B".repeat(6), "C".repeat(38));
    log(
        &token,
        &format!(
            "HTTP 401: {token}. /quests/1234567890123456789/heartbeat\n{}",
            "界".repeat(1200)
        ),
    );
    let entries = recent_logs();
    let serialized = serde_json::to_string(&entries).unwrap();
    assert!(
        !serialized.contains(&token),
        "Token leaked into console fields"
    );
    assert!(!serialized.contains("1234567890123456789"));
    assert!(entries[0].account.chars().count() <= 96);
    assert!(entries[0].message.chars().count() <= 1024);
    assert!(!entries[0].message.chars().any(char::is_control));
    assert!(entries[0].message.contains("HTTP 401"));
    clear_logs();
    assert!(recent_logs().is_empty());
}
