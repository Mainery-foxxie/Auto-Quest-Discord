"""Synthetic inputs for the original helpers; no account data or API access."""

import json
import sys

quests = [
    {},
    {"id": "123"},
    {"id": "456", "config": {"messages": {"quest_name": "  星のクエスト 🎮  "}}},
    {"config": {"application": {"name": "Game"}}},
    {"userStatus": None, "user_status": {"enrolled_at": "2026-12-16T00:00:00Z"}},
]
for task_key in ("taskConfig", "task_config", "taskConfigV2", "task_config_v2"):
    for task in ("WATCH_VIDEO", "WATCH_VIDEO_ON_MOBILE", "PLAY_ON_DESKTOP", "PLAY_ACTIVITY", "ACHIEVEMENT_IN_ACTIVITY", "PLAY_ON_XBOX", "STREAM_ON_DESKTOP"):
        quests.append({"id": "123", "config": {task_key: {"tasks": {task: {"target": 60}}}}})
for status_key in ("userStatus", "user_status"):
    for key in ("enrolledAt", "enrolled_at", "completedAt", "completed_at"):
        quests.append({status_key: {key: "2026-12-16T00:00:00Z"}})
for quest in quests:
    for name in ("get_task_config", "get_quest_name", "get_user_status", "is_enrolled", "is_completed", "get_task_type"):
        sys.stdout.write(json.dumps({"fn": name, "args": [quest]}, ensure_ascii=True) + "\n")
