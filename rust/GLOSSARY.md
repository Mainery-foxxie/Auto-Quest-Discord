# Names

- Quest: one server quest payload, parsed into Quest.
- Scan: GET /quests/@me, once per POLL_INTERVAL by default 60 seconds.
- Enrollment: POST /quests/{id}/enroll, independent of progress routes.
- Video: WATCH_VIDEO variants, server progress in seconds.
- Heartbeat: PLAY/STREAM tasks, server-confirmed progress.
- Launch: a launch-type task whose activation workflow must be verified before sending anything.
- Cooldown: server-defined monotonic deadline; no thread sleeps inside the handler.
- Account: one API client, token, optional proxy/country and independent cooldown state.
