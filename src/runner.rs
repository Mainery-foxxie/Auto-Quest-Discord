use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{BufRead, IsTerminal, Write},
    process::Command,
    sync::{Arc, Mutex as StdMutex, OnceLock},
    time::Duration,
};

use chrono::Utc;
use reqwest::{Method, Url};
use serde_json::{Value, json};
use tokio::{
    sync::{Mutex, mpsc, watch},
    task::JoinSet,
    time::{Instant, MissedTickBehavior},
};

use crate::{
    api::{Api, Outcome},
    config::Config,
    quest::{Quest, TaskKind, parse_quest},
};

pub struct View {
    pub account: String,
    pub quest: Quest,
    pub status: String,
    pub paused: bool,
    launch_attempted: bool,
}

pub type Views = Arc<Mutex<Vec<View>>>;

const MAX_LOG_ENTRIES: usize = 200;
static LOGS: OnceLock<StdMutex<VecDeque<LogEntry>>> = OnceLock::new();

#[derive(Clone, serde::Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub account: String,
    pub message: String,
}

fn logs() -> &'static StdMutex<VecDeque<LogEntry>> {
    LOGS.get_or_init(|| StdMutex::new(VecDeque::new()))
}

pub fn recent_logs() -> Vec<LogEntry> {
    logs()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .cloned()
        .collect()
}

pub fn clear_logs() {
    logs()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

#[derive(Clone, Default, serde::Serialize)]
pub struct ScanStatus {
    pub last_success: Option<i64>,
    pub problem: Option<String>,
}

type Scans = watch::Sender<Vec<ScanStatus>>;

#[derive(serde::Serialize)]
pub struct QuestView {
    pub number: usize,
    pub account: String,
    pub name: String,
    pub reward: String,
    pub task: String,
    pub progress: f64,
    pub target: f64,
    pub status: String,
    pub paused: bool,
    pub completed: bool,
    pub active: bool,
    pub stopped: bool,
    pub can_launch: bool,
}

/// Export display data only; raw quest responses may contain private metadata.
pub async fn snapshot(views: &Views) -> Vec<QuestView> {
    views
        .lock()
        .await
        .iter()
        .enumerate()
        .filter(|(_, row)| row.status != "unavailable")
        .map(|(index, row)| QuestView {
            number: index + 1,
            account: row.account.clone(),
            name: row.quest.name.clone(),
            reward: row.quest.reward.clone(),
            task: row.quest.task.clone(),
            progress: row.quest.progress,
            target: row.quest.target,
            status: row.status.clone(),
            paused: row.paused,
            completed: row.quest.completed,
            active: row.status != "stopped" && row.quest.active(Utc::now()),
            stopped: row.status == "stopped",
            can_launch: quest_launch_target(&row.quest).is_some(),
        })
        .collect()
}

#[derive(Clone)]
struct Worker {
    row: usize,
    next: Instant,
    enrolled: bool,
    stream_key: String,
}

type JobResult = (String, Quest, Worker, Result<(String, Duration), String>);

fn heartbeat_payload(quest: &Quest, worker: &Worker, terminal: bool) -> Option<Value> {
    if quest.task.starts_with("STREAM_") {
        Some(json!({"stream_key":worker.stream_key,"terminal":terminal}))
    } else {
        quest
            .application_id()
            .map(|application_id| json!({"application_id":application_id,"terminal":terminal}))
    }
}

fn login_error(account: &str, status: u16) -> String {
    if status == 401 {
        format!("{account}: login rejected (HTTP 401); update the token")
    } else {
        format!(
            "{account}: access denied (HTTP 403); check your account in Discord and your network or proxy"
        )
    }
}

#[derive(serde::Serialize)]
pub struct ConnectionCheck {
    pub account: String,
    pub ok: bool,
    pub message: String,
}

/// Check account and quest access without enrolling, opening or progressing quests.
pub async fn check_connection(config: Config) -> Vec<ConnectionCheck> {
    let build = crate::api::build_number().await;
    let mut results = Vec::new();
    for (index, account) in config.accounts.iter().enumerate() {
        let label = format!("Account {}", index + 1);
        results.push(match Api::with_identity(account, build).await {
            Ok(api) => check_account(&api, &label).await,
            Err(message) => ConnectionCheck {
                account: label,
                ok: false,
                message,
            },
        });
    }
    results
}

async fn check_account(api: &Api, label: &str) -> ConnectionCheck {
    let check = async {
        let username = match api.request(Method::GET, "/users/@me", None).await? {
            Outcome::Data(user) => user["username"].as_str()
                .filter(|name| !name.is_empty()).ok_or("Invalid account response from Discord")?.to_owned(),
            Outcome::Rejected(rejection @ crate::api::ApiRejection { status: 401 | 403, .. }) => {
                return Err(login_error(label, rejection.status));
            }
            Outcome::Rejected(rejection) => {
                return Err(format!("Login HTTP {}; try again later", rejection.status));
            }
            Outcome::Deferred(delay) => return Err(format!("Login cooldown; retry in {:.0} seconds", delay.as_secs_f64().ceil())),
        };
        match api.request(Method::GET, "/quests/@me", None).await? {
            Outcome::Data(body) => {
                let quests = body.as_array().or_else(|| body.get("quests").and_then(Value::as_array))
                    .ok_or("Login works, but Discord returned an invalid quest response")?;
                let count = quests.len();
                let noun = if count == 1 { "quest" } else { "quests" };
                Ok(format!("{username}: loaded {count} {noun} (read-only). Quest actions were not tested."))
            }
            Outcome::Rejected(rejection) => Err(format!("Login works, but quest access returned HTTP {}; check Discord and your network or proxy", rejection.status)),
            Outcome::Deferred(delay) => Err(format!("Login works; quest cooldown, retry in {:.0} seconds", delay.as_secs_f64().ceil())),
        }
    }.await;
    ConnectionCheck {
        account: label.into(),
        ok: check.is_ok(),
        message: check.unwrap_or_else(|error: String| error),
    }
}

fn write_log(account: &str, message: &str, quest_id: Option<&str>) {
    let timestamp = Utc::now().format("%H:%M:%S").to_string();
    println!("{timestamp} [{account}] {message}");
    let account = crate::api::safe_diagnostic(account, 96);
    let message = quest_id.map_or_else(
        || message.to_owned(),
        |quest_id| message.replace(quest_id, "[redacted quest id]"),
    );
    let message = crate::api::safe_diagnostic(&message, 1024);
    let mut logs = logs()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if logs.len() == MAX_LOG_ENTRIES {
        logs.pop_front();
    }
    logs.push_back(LogEntry {
        timestamp,
        account,
        message,
    });
}

pub fn log(account: &str, message: &str) {
    write_log(account, message, None);
}

fn log_quest(account: &str, quest_id: &str, message: &str) {
    write_log(account, message, Some(quest_id));
}

pub async fn run(config: Config, once: bool) -> Result<(), String> {
    let views: Views = Arc::new(Mutex::new(Vec::new()));
    let (input_tx, input_rx) = mpsc::channel(16);
    let interactive = !once && std::io::stdin().is_terminal();
    if interactive {
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else {
                    break;
                };
                if input_tx.blocking_send(line).is_err() {
                    break;
                }
            }
        });
    }
    let mut display = tokio::time::interval(Duration::from_secs(5));
    display.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let (errors, _errors) = watch::channel(None);
    let run = run_controlled(
        config,
        once,
        views.clone(),
        input_rx,
        open_target,
        errors,
        None,
    );
    tokio::pin!(run);
    loop {
        tokio::select! {
            result = &mut run => return result,
            _ = tokio::signal::ctrl_c() => return Ok(()),
            _ = display.tick(), if interactive => show(&views).await,
        }
    }
}

/// Run inside an app runtime. Dropping this future cancels its account workers.
pub async fn run_controlled(
    config: Config,
    once: bool,
    views: Views,
    input_rx: mpsc::Receiver<String>,
    open: impl Fn(&Url) -> Result<(), String> + Clone + Send + Sync + 'static,
    errors: watch::Sender<Option<String>>,
    scans: Option<Scans>,
) -> Result<(), String> {
    let build = crate::api::build_number().await;
    let config = Arc::new(config);
    let mut accounts = JoinSet::new();
    for index in 0..config.accounts.len() {
        let (config, views, open) = (config.clone(), views.clone(), open.clone());
        let scans = scans.clone();
        accounts.spawn(async move {
            let api = Api::with_identity(&config.accounts[index], build)
                .await
                .map_err(|error| format!("Account {}: {error}", index + 1))?;
            run_account(api, config, views, index, once, scans, open).await
        });
    }
    monitor_accounts(accounts, once, views, input_rx, open, errors).await
}

async fn monitor_accounts(
    mut accounts: JoinSet<Result<(), String>>,
    once: bool,
    views: Views,
    mut input_rx: mpsc::Receiver<String>,
    open: impl Fn(&Url) -> Result<(), String> + Send + Sync,
    errors: watch::Sender<Option<String>>,
) -> Result<(), String> {
    let mut input_open = !once;
    let mut failures = Vec::new();
    loop {
        tokio::select! {
            result = accounts.join_next() => {
                match result {
                    Some(Ok(Err(error))) => { log("ERROR", &error); failures.push(error); }
                    Some(Err(_)) => failures.push("Account worker stopped unexpectedly".into()),
                    _ => {}
                }
                if !failures.is_empty() { errors.send_replace(Some(failures.join("; "))); }
                if accounts.is_empty() { break; }
            }
            line = input_rx.recv(), if input_open => {
                if let Some(line) = line { handle_input(&line, &views, &open).await; }
                else { input_open = false; }
            }
        }
    }
    accounts.abort_all();
    while accounts.join_next().await.is_some() {}
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

async fn run_account(
    api: Api,
    config: Arc<Config>,
    views: Views,
    index: usize,
    once: bool,
    scans: Option<Scans>,
    open: impl Fn(&Url) -> Result<(), String> + Send + Sync,
) -> Result<(), String> {
    let label = format!("Account {}", index + 1);
    let mut account_name = label.clone();
    let mut logged_in = false;
    let mut workers: HashMap<String, Worker> = HashMap::new();
    let api = Arc::new(api);
    let mut jobs: JoinSet<JobResult> = JoinSet::new();
    let mut scan = tokio::time::interval(config.poll_interval);
    scan.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    log(
        &label,
        &format!(
            "Scanning every {}s; API cooldowns are deferred",
            config.poll_interval.as_secs_f64()
        ),
    );
    let result = async { loop {
        tokio::select! {
            _ = scan.tick() => {
                let mut problem = None;
                if !logged_in {
                    match api.request(Method::GET, "/users/@me", None).await {
                        Ok(Outcome::Data(user)) => {
                            account_name = user["username"].as_str().unwrap_or(&label).to_owned();
                            logged_in = true;
                            log(&account_name, "Connected");
                        }
                        Ok(Outcome::Deferred(delay)) => problem = Some(format!("Login deferred for {:.0}s", delay.as_secs_f64().ceil())),
                        Ok(Outcome::Rejected(rejection)) if matches!(rejection.status, 401 | 403) => return Err(login_error(&label, rejection.status)),
                        Ok(Outcome::Rejected(rejection)) => problem = Some(format!("Login HTTP {}", rejection.status)),
                        Err(error) => problem = Some(error),
                    }
                }
                if logged_in {
                    problem = scan_quests(&api, &config, &views, &label, &account_name, &mut workers).await?;
                }
                if let Some(reason) = &problem { log(&account_name, reason); }
                if let Some(scans) = &scans {
                    scans.send_modify(|states| {
                        if let Some(state) = states.get_mut(index) {
                            if problem.is_none() { state.last_success = Some(Utc::now().timestamp()); }
                            state.problem = problem.clone();
                        }
                    });
                }
                if once { return if problem.is_none() { Ok(()) } else { Err(format!("{label}: one-time scan did not succeed")) }; }
            }
            result = jobs.join_next(), if !jobs.is_empty() => {
                let (qid, quest, updated, result) = result.ok_or("Quest job disappeared")?.map_err(|_| "Quest worker stopped unexpectedly")?;
                let (status, delay) = result?;
                if let Some(worker) = workers.get_mut(&qid) {
                    let mut rows = views.lock().await;
                    let row = &mut rows[worker.row];
                    if row.quest.task != quest.task { continue; }
                    let newly_enrolled = worker.enrolled && !updated.enrolled;
                    worker.enrolled |= updated.enrolled;
                    worker.next = if newly_enrolled { Instant::now() } else { Instant::now().checked_add(delay).unwrap_or_else(Instant::now) };
                    row.quest.progress = row.quest.progress.max(quest.progress);
                    row.quest.completed |= quest.completed;
                    row.quest.enrolled_at = row.quest.enrolled_at.or(quest.enrolled_at);
                    if row.status != "unavailable" { row.status = if row.quest.completed { "done".into() } else { status }; }
                }
            }
            _ = tick.tick(), if logged_in && !once => {
                {
                    let mut rows = views.lock().await;
                    for worker in workers.values() {
                        auto_launch(&mut rows[worker.row], &config, &open);
                    }
                }
                if !jobs.is_empty() { continue; }
                let mut due: Vec<_> = workers.iter().collect();
                due.sort_by_key(|(_, w)| w.next);
                for (qid, worker) in due {
                    if worker.next > Instant::now() { continue; }
                    let (mut quest, paused) = {
                        let rows = views.lock().await;
                        let row = &rows[worker.row];
                        (row.quest.clone(), row.paused || row.status == "unavailable" || row.status.starts_with("restricted"))
                    };
                    if paused || quest.completed || !quest.active(Utc::now()) { continue; }
                    let (api,config,account,qid,mut worker) = (api.clone(),config.clone(),account_name.clone(),qid.clone(),worker.clone());
                    jobs.spawn(async move {
                        let result = progress(&api, &config, &account, &mut quest, &mut worker).await;
                        (qid,quest,worker,result)
                    });
                    break;
                }
            }
        }
    } }.await;
    if let Err(error) = &result {
        if let Some(scans) = &scans {
            scans.send_modify(|states| {
                if let Some(state) = states.get_mut(index) {
                    state.problem = Some(error.clone());
                }
            });
        }
        let mut rows = views.lock().await;
        for worker in workers.values() {
            let row = &mut rows[worker.row];
            if row.quest.active(Utc::now()) && row.status != "unavailable" {
                row.status = "stopped".into();
            }
        }
    }
    result
}

async fn scan_quests(
    api: &Api,
    config: &Config,
    views: &Views,
    label: &str,
    name: &str,
    workers: &mut HashMap<String, Worker>,
) -> Result<Option<String>, String> {
    let body = match api.request(Method::GET, "/quests/@me", None).await {
        Ok(Outcome::Data(body)) => body,
        Ok(Outcome::Deferred(delay)) => {
            return Ok(Some(format!(
                "Scan deferred for {:.0}s",
                delay.as_secs_f64().ceil()
            )));
        }
        Ok(Outcome::Rejected(rejection)) if matches!(rejection.status, 401 | 403) => {
            verify_login(api, label).await?;
            return Ok(Some(
                "Quest scan rejected; login remains valid, retry next scan".into(),
            ));
        }
        Ok(Outcome::Rejected(rejection)) => {
            return Ok(Some(format!(
                "Quest list unavailable ({})",
                rejection.diagnostic()
            )));
        }
        Err(error) => return Ok(Some(error)),
    };
    let Some(raw_quests) = body
        .as_array()
        .or_else(|| body.get("quests").and_then(Value::as_array))
    else {
        return Ok(Some("Quest response has no quest list".into()));
    };
    let blocked = body
        .get("quest_enrollment_blocked_until")
        .and_then(Value::as_str)
        .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
        .is_some_and(|until| until > Utc::now());
    if blocked {
        log(
            name,
            "Enrollment is blocked by Discord; existing tasks continue",
        );
    }
    let mut seen = HashSet::new();
    for raw in raw_quests {
        let Some(quest) = parse_quest(raw.clone()) else {
            continue;
        };
        let qid = quest.id.clone();
        seen.insert(quest.id.clone());
        let current = if let Some(worker) = workers.get(&quest.id) {
            worker.row
        } else {
            let mut rows = views.lock().await;
            let row = rows.len();
            rows.push(View {
                account: name.into(),
                quest: quest.clone(),
                status: "queued".into(),
                paused: false,
                launch_attempted: false,
            });
            workers.insert(
                quest.id.clone(),
                Worker {
                    row,
                    next: Instant::now(),
                    enrolled: quest.enrolled(),
                    stream_key: format!(
                        "call:{}:1",
                        rand::random_range(100_000_000_000_000_000_u64..999_999_999_999_999_999)
                    ),
                },
            );
            row
        };
        let mut rows = views.lock().await;
        let row = &mut rows[current];
        if row.status == "unavailable" {
            row.status = "queued".into();
        }
        // Keep enrollment/progress learned after the last scan until Discord catches up.
        let mut fresh = quest;
        fresh.progress = fresh.progress.max(row.quest.progress);
        fresh.completed |= row.quest.completed;
        fresh.enrolled_at = fresh.enrolled_at.or(row.quest.enrolled_at);
        row.quest = fresh;
        let active = row.quest.active(Utc::now());
        if row.quest.completed {
            row.status = "done".into();
        } else if !active {
            row.status = "expired".into();
        } else if blocked && !row.quest.enrolled() {
            row.status = "enrollment blocked".into();
        }
        let enrolled = row.quest.enrolled();
        drop(rows);
        if let Some(worker) = workers.get_mut(&qid) {
            if enrolled && !worker.enrolled {
                worker.next = Instant::now();
            }
            worker.enrolled |= enrolled;
            if blocked && !worker.enrolled {
                worker.next = Instant::now() + config.poll_interval;
            }
        }
    }
    let mut rows = views.lock().await;
    for (qid, worker) in workers.iter() {
        if !seen.contains(qid) {
            rows[worker.row].status = "unavailable".into();
        }
    }
    log(name, &format!("Found {} quests", raw_quests.len()));
    Ok(None)
}

async fn progress(
    api: &Api,
    config: &Config,
    account: &str,
    quest: &mut Quest,
    worker: &mut Worker,
) -> Result<(String, Duration), String> {
    let cadence = if quest.kind() == TaskKind::Video {
        Duration::from_secs(1)
    } else {
        config.heartbeat_interval
    };
    if quest.kind() == TaskKind::Unsupported {
        return Ok((format!("unsupported: {}", quest.task), config.poll_interval));
    }
    if quest.completed {
        return Ok(("done".into(), config.poll_interval));
    }
    if !worker.enrolled {
        if !config.auto_accept {
            return Ok(("not enrolled".into(), config.poll_interval));
        }
        let body = json!({"location":11,"is_targeted":false,"metadata_raw":null,"metadata_sealed":null,
            "traffic_metadata_raw":quest.raw.get("traffic_metadata_raw"), "traffic_metadata_sealed":quest.raw.get("traffic_metadata_sealed")});
        match api
            .request(
                Method::POST,
                &format!("/quests/{}/enroll", quest.id),
                Some(&body),
            )
            .await
        {
            Ok(Outcome::Data(status)) => {
                worker.enrolled = true;
                quest.enrolled_at = Some(Utc::now());
                quest.refresh_progress(&status);
                log_quest(account, &quest.id, &format!("Enrolled: {}", quest.name));
                return Ok((
                    if quest.completed { "done" } else { "enrolled" }.into(),
                    Duration::ZERO,
                ));
            }
            result => {
                return request_result(api, result, account, quest, config.poll_interval).await;
            }
        }
    }
    let (path, body) = match quest.kind() {
        TaskKind::Video => {
            let elapsed = quest
                .enrolled_at
                .map(|at| (Utc::now() - at).num_milliseconds() as f64 / 1000.0)
                .unwrap_or(0.0);
            if elapsed + 10.0 - quest.progress < 7.0 {
                return Ok(("running".into(), cadence));
            }
            (
                format!("/quests/{}/video-progress", quest.id),
                json!({"timestamp":quest.target.min(quest.progress + 7.0)}),
            )
        }
        TaskKind::Heartbeat => {
            let Some(body) = heartbeat_payload(quest, worker, false) else {
                return Ok(("missing application id".into(), config.poll_interval));
            };
            (format!("/quests/{}/heartbeat", quest.id), body)
        }
        TaskKind::Launch => (
            format!("/quests/{}/in-platform/check", quest.id),
            Value::Null,
        ),
        TaskKind::Achievement => {
            return Ok(("complete in app; monitoring".into(), config.poll_interval));
        }
        TaskKind::Unsupported => {
            return Ok((format!("unsupported: {}", quest.task), config.poll_interval));
        }
    };
    match api
        .request(
            Method::POST,
            &path,
            if body.is_null() { None } else { Some(&body) },
        )
        .await
    {
        Ok(Outcome::Data(body)) => {
            quest.refresh_progress(&body);
            if config.log_progress {
                log_quest(
                    account,
                    &quest.id,
                    &format!(
                        "{}: {:.0}/{:.0} [{}]",
                        quest.name, quest.progress, quest.target, quest.task
                    ),
                );
            }
            if quest.completed {
                if quest.kind() == TaskKind::Heartbeat {
                    if let Some(body) = heartbeat_payload(quest, worker, true) {
                        let _ = api.request(Method::POST, &path, Some(&body)).await;
                    }
                }
                log_quest(account, &quest.id, &format!("Done: {}", quest.name));
                Ok(("done".into(), cadence))
            } else {
                Ok((
                    if quest.progress >= quest.target {
                        "awaiting confirmation".into()
                    } else {
                        "running".into()
                    },
                    cadence,
                ))
            }
        }
        result => request_result(api, result, account, quest, cadence).await,
    }
}

async fn verify_login(api: &Api, account: &str) -> Result<(), String> {
    if let Ok(Outcome::Rejected(rejection)) = api.request(Method::GET, "/users/@me", None).await {
        if matches!(rejection.status, 401 | 403) {
            return Err(login_error(account, rejection.status));
        }
    }
    Ok(())
}

async fn request_result(
    api: &Api,
    result: Result<Outcome, String>,
    account: &str,
    quest: &Quest,
    cadence: Duration,
) -> Result<(String, Duration), String> {
    match result {
        Ok(Outcome::Deferred(delay)) => {
            log_quest(
                account,
                &quest.id,
                &format!(
                    "{}: API cooldown {:.1}s ({:.1}m); deferred",
                    quest.name,
                    delay.as_secs_f64(),
                    delay.as_secs_f64() / 60.0
                ),
            );
            Ok((
                format!("cooldown {:.0}s", delay.as_secs_f64()),
                delay.max(Duration::from_millis(500)),
            ))
        }
        Ok(Outcome::Rejected(rejection)) if rejection.status == 401 => {
            #[cfg(feature = "mobile")]
            let diagnostic = rejection.diagnostic_for_quest(&quest.id);
            #[cfg(not(feature = "mobile"))]
            let diagnostic = rejection.diagnostic();
            Err(format!(
                "{account}: Discord rejected a quest action ({diagnostic}). This account stopped. Check the quest in Discord."
            ))
        }
        Ok(Outcome::Rejected(rejection)) if rejection.status == 403 => {
            verify_login(api, account).await?;
            log_quest(
                account,
                &quest.id,
                &format!(
                    "{}: {}; check this quest in Discord",
                    quest.name,
                    rejection.diagnostic()
                ),
            );
            Ok((
                "restricted HTTP 403".into(),
                cadence.max(Duration::from_secs(60)),
            ))
        }
        Ok(Outcome::Rejected(rejection)) => {
            log_quest(
                account,
                &quest.id,
                &format!("{}: {}", quest.name, rejection.diagnostic()),
            );
            Ok((
                format!("HTTP {}", rejection.status),
                cadence.max(Duration::from_secs(60)),
            ))
        }
        Err(error) => {
            log_quest(account, &quest.id, &format!("{}: {error}", quest.name));
            Ok((
                "connection error".into(),
                cadence.max(Duration::from_secs(5)),
            ))
        }
        Ok(Outcome::Data(_)) => Ok(("queued".into(), cadence)),
    }
}

pub fn safe_launch_target(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let host = url.host_str()?;
    let parts: Vec<_> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    let id = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
    let code = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    };
    let discord_path = matches!(parts.as_slice(), ["activities" | "quests", value] if id(value))
        || matches!(parts.as_slice(), ["invite", value] if code(value))
        || matches!(parts.as_slice(), ["quest-home"]);
    let allowed = match url.scheme() {
        "https" => {
            (matches!(host, "discord.com" | "www.discord.com") && discord_path)
                || (host == "discord.gg" && matches!(parts.as_slice(), [value] if code(value)))
        }
        "discord" => {
            (matches!(host, "quests" | "activities")
                && matches!(parts.as_slice(), [value] if id(value)))
                || (host == "-" && matches!(parts.as_slice(), ["quests", value] if id(value)))
        }
        _ => false,
    };
    allowed.then_some(url)
}

fn quest_launch_target(quest: &Quest) -> Option<Url> {
    if matches!(
        quest.task.as_str(),
        "ACHIEVEMENT_IN_PLATFORM" | "PLAY_ACTIVITY" | "ACHIEVEMENT_IN_ACTIVITY"
    ) {
        return quest
            .launch_target()
            .as_deref()
            .and_then(safe_launch_target)
            .or_else(|| Url::parse("https://discord.com/quest-home").ok());
    }
    let raw = quest.launch_target()?;
    let url = Url::parse(&raw).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none())
    .then_some(url)
}

fn open_target(target: &Url) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let result = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", target.as_str()])
        .spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(target.as_str()).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let result = Command::new("xdg-open").arg(target.as_str()).spawn();
    result
        .map(|_| ())
        .map_err(|_| "Cannot open launch target; open the displayed Discord URL manually".into())
}

fn launch_quest(row: &mut View, open: &impl Fn(&Url) -> Result<(), String>) {
    let Some(target) = quest_launch_target(&row.quest) else {
        log(
            &row.account,
            "No supported launch target; open this quest in Discord",
        );
        return;
    };
    row.launch_attempted = true;
    match open(&target) {
        Ok(()) => log_quest(
            &row.account,
            &row.quest.id,
            &format!(
                "Opened {} in the system browser/client; check its Discord account, complete in-app steps; monitoring Discord",
                row.quest.name
            ),
        ),
        Err(error) => log_quest(
            &row.account,
            &row.quest.id,
            &format!("{}: {error}; use launch <number> to retry", row.quest.name),
        ),
    }
}

fn auto_launch(row: &mut View, config: &Config, open: &impl Fn(&Url) -> Result<(), String>) {
    if !config.auto_launch
        || row.launch_attempted
        || row.paused
        || row.status == "unavailable"
        || row.status.starts_with("restricted")
        || !row.quest.enrolled()
        || !row.quest.active(Utc::now())
        || !matches!(
            row.quest.task.as_str(),
            "PLAY_ACTIVITY" | "ACHIEVEMENT_IN_ACTIVITY" | "ACHIEVEMENT_IN_PLATFORM"
        )
    {
        return;
    }
    launch_quest(row, open);
}

async fn handle_input(line: &str, views: &Views, open: &impl Fn(&Url) -> Result<(), String>) {
    let mut parts = line.split_whitespace();
    let first = parts.next().unwrap_or("");
    let launch = matches!(first, "launch" | "l");
    let index = if launch {
        parts.next().unwrap_or("")
    } else {
        first
    }
    .parse::<usize>()
    .ok()
    .and_then(|v| v.checked_sub(1));
    let mut rows = views.lock().await;
    let Some(row) = index.and_then(|i| rows.get_mut(i)) else {
        log(
            "INPUT",
            "Use a quest number to pause/resume, or launch <number>",
        );
        return;
    };
    if matches!(row.status.as_str(), "unavailable" | "stopped") {
        log(
            &row.account,
            "This quest is no longer running; reconnect the account",
        );
        return;
    }
    if launch {
        launch_quest(row, open);
    } else if !row.quest.completed {
        row.paused = !row.paused;
        if !row.paused && row.status.starts_with("restricted") {
            row.status = "queued".into();
        }
        log(
            &row.account,
            if row.paused {
                "Quest paused"
            } else {
                "Quest resumed"
            },
        );
    }
}

async fn show(views: &Views) {
    let rows = views.lock().await;
    println!("\n #  Account       Quest                              Progress      Status");
    for (i, row) in rows.iter().enumerate().filter(|(_, r)| {
        r.status != "unavailable" && r.quest.active(Utc::now()) && !r.quest.completed
    }) {
        let name: String = row.quest.name.chars().take(32).collect();
        let account: String = row.account.chars().take(12).collect();
        println!(
            "{:>2}  {:12}  {:32}  {:>5.0}/{:<5.0}  {}",
            i + 1,
            account,
            name,
            row.quest.progress,
            row.quest.target,
            if row.paused { "paused" } else { &row.status }
        );
    }
    println!("Number + Enter = pause/resume | launch <number> = open quest | Ctrl+C = stop\n");
    let _ = std::io::stdout().flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn serve(replies: Vec<(u16, Value)>) -> (Api, tokio::task::JoinHandle<()>) {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            for (status, body) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 8192];
                assert!(socket.read(&mut bytes).await.unwrap() > 0);
                let body = body.to_string();
                socket.write_all(format!("HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
            }
        });
        (api, server)
    }

    #[tokio::test]
    async fn connection_check_reports_authentication_quest_access_and_cooldowns() {
        for (replies, ok, detail) in [
            (vec![(401, json!({}))], false, "401"),
            (vec![(403, json!({}))], false, "403"),
            (vec![(429, json!({"retry_after":95}))], false, "95"),
            (vec![(200, json!({}))], false, "account response"),
            (
                vec![(200, json!({"username":"offline"})), (403, json!({}))],
                false,
                "quest access",
            ),
            (
                vec![
                    (200, json!({"username":"offline"})),
                    (429, json!({"retry_after":95})),
                ],
                false,
                "95",
            ),
            (
                vec![(200, json!({"username":"offline"})), (200, json!({}))],
                false,
                "quest response",
            ),
            (
                vec![
                    (200, json!({"username":"offline"})),
                    (200, json!({"quests":[]})),
                ],
                true,
                "0 quests",
            ),
        ] {
            let (api, server) = serve(replies).await;
            let result = check_account(&api, "Account 1").await;
            assert_eq!(result.ok, ok, "{}", result.message);
            assert!(result.message.contains(detail), "{}", result.message);
            assert!(!result.message.contains("offline-test"));
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn connection_check_uses_only_get_and_returns_no_raw_metadata() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            for (path, body) in [
                (
                    "/users/@me",
                    json!({"username":"offline", "email":"private@example.com"}),
                ),
                (
                    "/quests/@me",
                    json!({"quests":[{"id":"one", "private":"metadata"}]}),
                ),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 8192];
                let n = socket.read(&mut bytes).await.unwrap();
                assert!(String::from_utf8_lossy(&bytes[..n]).starts_with(&format!("GET {path} ")));
                let body = body.to_string();
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
            }
        });
        let result = check_account(&api, "Account 1").await;
        assert!(result.ok);
        assert!(result.message.contains("1 quest (read-only)"));
        assert!(!serde_json::to_string(&result).unwrap().contains("private"));
        server.await.unwrap();
        let offline = check_account(&api, "Account 1").await;
        assert!(!offline.ok);
        assert!(offline.message.contains("connection"));
    }

    #[tokio::test]
    async fn readable_login_after_quest_list_401_retries_instead_of_stopping() {
        for status in [401, 403] {
            let (api, server) = serve(vec![
                (
                    status,
                    json!({"code": 40001, "message": "Quest abc123 unavailable"}),
                ),
                (200, json!({"username":"offline"})),
            ])
            .await;
            let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
            let result = scan_quests(
                &api,
                &config,
                &Views::default(),
                "Account 1",
                "offline",
                &mut HashMap::new(),
            )
            .await;
            assert_eq!(
                result.unwrap(),
                Some("Quest scan rejected; login remains valid, retry next scan".into())
            );
            server.await.unwrap();
        }
    }

    #[test]
    fn retained_quest_diagnostics_hide_short_numeric_and_alphanumeric_ids() {
        clear_logs();
        log_quest("QuestPrivacyTest", "123", "numeric fallback Quest#123");
        log_quest(
            "QuestPrivacyTest",
            "abc123",
            "response message: Quest abc123 unavailable",
        );
        let messages: Vec<_> = recent_logs()
            .into_iter()
            .filter(|entry| entry.account == "QuestPrivacyTest")
            .map(|entry| entry.message)
            .collect();
        assert_eq!(messages.len(), 2);
        assert!(!messages[0].contains("123"));
        assert!(!messages[1].contains("abc123"));
        clear_logs();
    }

    #[tokio::test]
    async fn forbidden_login_is_distinct_from_an_invalid_token() {
        for initial in [true, false] {
            let (api, server) = serve(vec![(403, json!({}))]).await;
            let error = if initial {
                run_account(
                    api,
                    Arc::new(Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap()),
                    Arc::new(Mutex::new(Vec::new())),
                    0,
                    true,
                    None,
                    open_target,
                )
                .await
                .unwrap_err()
            } else {
                verify_login(&api, "Account 1").await.unwrap_err()
            };
            assert!(
                error.contains("403"),
                "Missing access-denied status: {error}"
            );
            assert!(
                !error.contains("update the token"),
                "403 misdiagnosed: {error}"
            );
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn failed_account_rows_are_not_reported_as_active_or_controllable() {
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[{"id":"one","config":{"task_config":{"tasks":{"ACHIEVEMENT_IN_ACTIVITY":{"target":4}}}}}]})),
            (401, json!({})),
            (401, json!({})),
        ])
        .await;
        let views = Arc::new(Mutex::new(Vec::new()));
        let config = Arc::new(
            Config::from_value(&json!({
                "TOKENS":["offline-test"], "POLL_INTERVAL":0.01, "AUTO_ACCEPT":false
            }))
            .unwrap(),
        );
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            run_account(api, config, views.clone(), 0, false, None, open_target),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        let rows = snapshot(&views).await;
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].active, "Stopped account still appears active");
        handle_input("1", &views, &|_| panic!("Stopped quest launched")).await;
        assert!(
            !views.lock().await[0].paused,
            "Stopped quest accepted a control"
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn once_returns_failure_when_login_or_scan_fails() {
        for replies in [
            vec![(500, json!({}))],
            vec![(429, json!({"retry_after":90}))],
            vec![(200, json!({"username":"offline"})), (500, json!({}))],
            vec![(200, json!({"username":"offline"})), (200, json!({}))],
        ] {
            let (api, server) = serve(replies).await;
            let config = Arc::new(Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap());
            assert!(
                run_account(
                    api,
                    config,
                    Arc::new(Mutex::new(Vec::new())),
                    0,
                    true,
                    None,
                    open_target
                )
                .await
                .is_err()
            );
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn account_failure_is_visible_while_another_account_keeps_running() {
        let (api, server) = serve(vec![(401, json!({}))]).await;
        let config = Arc::new(Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap());
        let views = Arc::new(Mutex::new(Vec::new()));
        let mut accounts = JoinSet::new();
        accounts.spawn(run_account(
            api,
            config,
            views.clone(),
            0,
            false,
            None,
            open_target,
        ));
        let (release, keep_running) = tokio::sync::oneshot::channel();
        accounts.spawn(async move {
            let _ = keep_running.await;
            Ok(())
        });
        let (_input, receiver) = mpsc::channel(16);
        let (errors, mut observed) = tokio::sync::watch::channel(None);
        let monitor = tokio::spawn(monitor_accounts(
            accounts,
            false,
            views,
            receiver,
            open_target,
            errors,
        ));
        tokio::time::timeout(Duration::from_secs(2), observed.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            observed.borrow().as_deref(),
            Some("Account 1: login rejected (HTTP 401); update the token")
        );
        assert!(!monitor.is_finished());
        release.send(()).unwrap();
        let error = monitor.await.unwrap().unwrap_err();
        assert!(error.contains("Account 1: login rejected (HTTP 401); update the token"));
        assert!(!error.contains("offline-test"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn scan_resumes_newly_enrolled_tasks_and_reuses_removed_rows() {
        let raw = json!({"id":"one","config":{"task_config":{"tasks":{"WATCH_VIDEO":{"target":60}}}},"user_status":{"enrolled_at":"2026-12-16T00:00:00Z"}});
        let (api, server) = serve(vec![
            (200, json!({"quests":[raw.clone()]})),
            (200, json!({"quests":[]})),
            (200, json!({"quests":[raw.clone()]})),
        ])
        .await;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let views = Arc::new(Mutex::new(vec![View {
            account: "offline".into(),
            quest: parse_quest(raw).unwrap(),
            status: "cooldown".into(),
            paused: false,
            launch_attempted: true,
        }]));
        let mut workers = HashMap::from([(
            "one".to_owned(),
            Worker {
                row: 0,
                next: Instant::now() + Duration::from_secs(3000),
                enrolled: false,
                stream_key: "test".into(),
            },
        )]);
        scan_quests(&api, &config, &views, "Account 1", "offline", &mut workers)
            .await
            .unwrap();
        assert!(workers["one"].enrolled);
        assert!(workers["one"].next <= Instant::now());
        scan_quests(&api, &config, &views, "Account 1", "offline", &mut workers)
            .await
            .unwrap();
        assert_eq!(views.lock().await[0].status, "unavailable");
        scan_quests(&api, &config, &views, "Account 1", "offline", &mut workers)
            .await
            .unwrap();
        assert_eq!(views.lock().await.len(), 1);
        assert_ne!(views.lock().await[0].status, "unavailable");
        assert!(views.lock().await[0].launch_attempted);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn empty_scan_records_success_and_later_failure_keeps_the_timestamp() {
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[]})),
            (503, json!({"detail":"private fixture"})),
            (200, json!({"quests":[]})),
        ])
        .await;
        let (tx, mut rx) = watch::channel(vec![ScanStatus::default()]);
        let config =
            Config::from_value(&json!({"TOKENS":["offline-test"],"POLL_INTERVAL":0.2})).unwrap();
        let task = tokio::spawn(run_account(
            api,
            Arc::new(config),
            Views::default(),
            0,
            false,
            Some(tx),
            open_target,
        ));
        let next = |mut receiver: watch::Receiver<Vec<ScanStatus>>| async move {
            tokio::time::timeout(Duration::from_secs(3), receiver.changed())
                .await
                .unwrap()
                .unwrap();
            let row = receiver.borrow_and_update()[0].clone();
            (receiver, row)
        };
        let first;
        (rx, first) = next(rx).await;
        assert!(first.last_success.is_some() && first.problem.is_none());
        let failed;
        (rx, failed) = next(rx).await;
        assert_eq!(failed.last_success, first.last_success);
        let problem = failed.problem.unwrap();
        assert!(problem.contains("503") && !problem.contains("private fixture"));
        let (_, recovered) = next(rx).await;
        assert!(recovered.last_success.is_some() && recovered.problem.is_none());
        task.abort();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn refused_action_stops_even_when_the_list_was_readable() {
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[]})),
        ])
        .await;
        let check = check_account(&api, "Account 1").await;
        server.await.unwrap();
        assert!(check.ok);
        let quest = activity_view("ACHIEVEMENT_IN_ACTIVITY").quest;
        let error = request_result(
            &api,
            Ok(Outcome::Rejected(crate::api::ApiRejection {
                status: 401,
                code: Some(401),
                message: Some("Unauthorized".into()),
                method: "POST".into(),
                route: "/quests/:id/heartbeat".into(),
            })),
            "Account 1",
            &quest,
            Duration::from_secs(20),
        )
        .await
        .unwrap_err();
        assert!(error.contains("HTTP 401") && error.contains("quest action"));
        assert!(!error.contains("update the token"));
    }

    #[tokio::test]
    async fn successful_list_read_does_not_claim_action_access() {
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[]})),
        ])
        .await;
        let check = check_account(&api, "Account 1").await;
        server.await.unwrap();
        assert!(
            check.ok && check.message.contains("read-only"),
            "{}",
            check.message
        );
        assert!(!check.message.contains("quest access works"));
    }

    #[tokio::test]
    async fn one_rejected_quest_does_not_stop_a_valid_account() {
        let (api, server) =
            serve(vec![(403, json!({})), (200, json!({"username":"offline"}))]).await;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut quest = parse_quest(
            json!({"id":"one","config":{"task_config":{"tasks":{"WATCH_VIDEO":{"target":60}}}}}),
        )
        .unwrap();
        let mut worker = Worker {
            row: 0,
            next: Instant::now(),
            enrolled: false,
            stream_key: "test".into(),
        };
        assert!(
            progress(&api, &config, "offline", &mut quest, &mut worker)
                .await
                .is_ok()
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn scans_continue_while_a_progress_request_is_pending() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
            sync::oneshot,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let (started_tx, started_rx) = oneshot::channel();
        let (scanned_tx, scanned_rx) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut scans = 0;
            let mut started = Some(started_tx);
            let mut scanned = Some(scanned_tx);
            let mut pending = Vec::new();
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 8192];
                let n = socket.read(&mut bytes).await.unwrap();
                let text = String::from_utf8_lossy(&bytes[..n]);
                let body = if text.contains("/users/@me") {
                    json!({"username":"offline"})
                } else if text.contains("/heartbeat") {
                    if let Some(tx) = started.take() {
                        let _ = tx.send(());
                    }
                    pending.push(socket);
                    continue;
                } else {
                    scans += 1;
                    if scans >= 2 {
                        if let Some(tx) = scanned.take() {
                            let _ = tx.send(());
                        }
                    }
                    json!({"quests":[{"id":"one","config":{"application":{"id":"456"},"task_config":{"tasks":{"PLAY_ON_DESKTOP":{"target":60}}}},"user_status":{"enrolled_at":"2026-12-16T00:00:00Z"}}]})
                };
                let body = body.to_string();
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
        });
        let config = Arc::new(
            Config::from_value(&json!({"TOKENS":["offline-test"],"POLL_INTERVAL":0.1})).unwrap(),
        );
        let account = tokio::spawn(run_account(
            api,
            config,
            Arc::new(Mutex::new(Vec::new())),
            0,
            false,
            None,
            open_target,
        ));
        tokio::time::timeout(Duration::from_secs(3), started_rx)
            .await
            .unwrap()
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(1), scanned_rx).await;
        account.abort();
        server.abort();
        assert!(result.is_ok(), "A pending heartbeat delayed the next scan");
    }

    #[tokio::test(start_paused = true)]
    async fn scan_interval_has_exact_sixty_second_ticks() {
        let mut scan = tokio::time::interval(Duration::from_secs(60));
        scan.set_missed_tick_behavior(MissedTickBehavior::Skip);
        scan.tick().await;
        let now = Instant::now();
        scan.tick().await;
        assert_eq!(Instant::now() - now, Duration::from_secs(60));
    }

    #[tokio::test]
    async fn achievement_enrollment_confirmation_stops_further_work() {
        let (api, server) =
            serve(vec![(200, json!({"completed_at":"2026-12-18T00:00:00Z"}))]).await;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut quest = parse_quest(json!({"id":"one","config":{"task_config":{"tasks":{"ACHIEVEMENT_IN_ACTIVITY":{"target":4}}}}})).unwrap();
        let mut worker = Worker {
            row: 0,
            next: Instant::now(),
            enrolled: false,
            stream_key: "unused".into(),
        };
        let (status, _) = progress(&api, &config, "offline", &mut quest, &mut worker)
            .await
            .unwrap();
        assert!(quest.completed);
        assert_eq!(status, "done");
        server.await.unwrap();
    }

    fn activity_view(task: &str) -> View {
        View {
            account: "offline".into(),
            quest: parse_quest(json!({
                "id":"123",
                "config":{
                    "task_config_v2":{"tasks":{task:{
                        "target":4,
                        "applications":[{"id":"456"}],
                        "deep_link":"https://discord.gg/quest-code"
                    }}},
                    "cta_config":{"link":"https://games.example/play"}
                },
                "user_status":{"enrolled_at":"2026-12-18T00:00:00Z"}
            }))
            .unwrap(),
            status: "queued".into(),
            paused: false,
            launch_attempted: false,
        }
    }

    #[test]
    fn auto_launch_opens_each_eligible_quest_once_without_marking_completion() {
        use std::cell::RefCell;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        for (task, expected) in [
            ("PLAY_ACTIVITY", "https://discord.com/activities/456"),
            (
                "ACHIEVEMENT_IN_ACTIVITY",
                "https://discord.com/activities/456",
            ),
            ("ACHIEVEMENT_IN_PLATFORM", "https://discord.gg/quest-code"),
        ] {
            let mut row = activity_view(task);
            row.quest.progress = row.quest.target;
            let opened = RefCell::new(Vec::new());
            let open = |target: &Url| {
                opened.borrow_mut().push(target.to_string());
                Ok(())
            };
            auto_launch(&mut row, &config, &open);
            auto_launch(&mut row, &config, &open);
            assert_eq!(*opened.borrow(), [expected], "{task}");
            assert!(!row.quest.completed);
        }
    }

    #[test]
    fn auto_launch_skips_ineligible_or_disabled_quests() {
        for condition in [
            "paused",
            "unenrolled",
            "expired",
            "completed",
            "unavailable",
            "restricted HTTP 403",
            "disabled",
            "WATCH_VIDEO",
            "PLAY_ON_DESKTOP",
            "ACHIEVEMENT_IN_GAME",
            "UNKNOWN",
        ] {
            let task = if condition
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == '_')
            {
                condition
            } else {
                "ACHIEVEMENT_IN_ACTIVITY"
            };
            let mut row = activity_view(task);
            match condition {
                "paused" => row.paused = true,
                "unenrolled" => row.quest.enrolled_at = None,
                "expired" => row.quest.expires_at = Some(Utc::now() - chrono::Duration::seconds(1)),
                "completed" => row.quest.completed = true,
                "unavailable" | "restricted HTTP 403" => row.status = condition.into(),
                _ => {}
            }
            let config = Config::from_value(&json!({
                "TOKENS":["offline-test"], "AUTO_LAUNCH":condition != "disabled"
            }))
            .unwrap();
            auto_launch(&mut row, &config, &|_| panic!("Launched {condition}"));
            assert!(!row.launch_attempted, "{condition}");
        }
    }

    #[tokio::test]
    async fn failed_auto_launch_does_not_repeat_but_manual_retry_is_available() {
        use std::cell::Cell;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut row = activity_view("ACHIEVEMENT_IN_ACTIVITY");
        let attempts = Cell::new(0);
        let open = |_: &Url| {
            attempts.set(attempts.get() + 1);
            Err("Browser unavailable".into())
        };
        auto_launch(&mut row, &config, &open);
        auto_launch(&mut row, &config, &open);
        assert_eq!(attempts.get(), 1);
        assert!(!row.quest.completed);
        let views = Arc::new(Mutex::new(vec![row]));
        handle_input("launch 1", &views, &open).await;
        assert_eq!(attempts.get(), 2);
    }

    #[tokio::test]
    async fn manual_launch_prevents_duplicate_auto_launch() {
        use std::cell::Cell;
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let views = Arc::new(Mutex::new(vec![activity_view("ACHIEVEMENT_IN_ACTIVITY")]));
        let attempts = Cell::new(0);
        let open = |_: &Url| {
            attempts.set(attempts.get() + 1);
            Ok(())
        };
        handle_input("launch 1", &views, &open).await;
        auto_launch(&mut views.lock().await[0], &config, &open);
        assert_eq!(attempts.get(), 1);
    }

    #[tokio::test]
    async fn account_auto_launches_after_enrollment_without_stdin() {
        let mut raw = activity_view("ACHIEVEMENT_IN_ACTIVITY").quest.raw;
        raw["user_status"] = Value::Null;
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[raw]})),
            (200, json!({"enrolled_at":"2026-12-18T00:00:00Z"})),
        ])
        .await;
        let config = Arc::new(Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap());
        let views = Arc::new(Mutex::new(Vec::new()));
        let (opened, mut received) = mpsc::unbounded_channel();
        let account = tokio::spawn(run_account(
            api,
            config,
            views.clone(),
            0,
            false,
            None,
            move |target| {
                opened.send(target.to_string()).unwrap();
                Ok(())
            },
        ));
        let result = tokio::time::timeout(Duration::from_secs(4), received.recv()).await;
        account.abort();
        let _ = account.await;
        server.await.unwrap();
        assert_eq!(
            result.unwrap().as_deref(),
            Some("https://discord.com/activities/456")
        );
        assert!(received.try_recv().is_err());
        let rows = views.lock().await;
        assert!(rows[0].quest.enrolled());
        assert!(!rows[0].quest.completed);
    }

    #[tokio::test]
    async fn auto_launch_does_not_wait_for_first_activity_progress() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
            sync::oneshot,
        };
        for (task, path, expected) in [
            (
                "PLAY_ACTIVITY",
                "/quests/123/heartbeat",
                "https://discord.com/activities/456",
            ),
            (
                "ACHIEVEMENT_IN_PLATFORM",
                "/quests/123/in-platform/check",
                "https://discord.gg/quest-code",
            ),
        ] {
            let mut raw = activity_view(task).quest.raw;
            raw["user_status"] = Value::Null;
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
            let (started_tx, started_rx) = oneshot::channel();
            let (scanned_tx, scanned_rx) = oneshot::channel();
            let server = tokio::spawn(async move {
                let mut started = Some(started_tx);
                let mut scanned = Some(scanned_tx);
                let mut scans_while_pending = 0;
                let mut pending = Vec::new();
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut bytes = [0; 8192];
                    let n = socket.read(&mut bytes).await.unwrap();
                    let request = String::from_utf8_lossy(&bytes[..n]);
                    let body = if request.starts_with("GET /users/@me ") {
                        json!({"username":"offline"})
                    } else if request.starts_with("POST /quests/123/enroll ") {
                        json!({"enrolled_at":"2026-12-18T00:00:00Z"})
                    } else if request.starts_with(&format!("POST {path} ")) {
                        if let Some(tx) = started.take() {
                            let _ = tx.send(());
                        }
                        pending.push(socket);
                        continue;
                    } else {
                        assert!(request.starts_with("GET /quests/@me "));
                        if started.is_none() {
                            scans_while_pending += 1;
                            if scans_while_pending >= 12 {
                                if let Some(tx) = scanned.take() {
                                    let _ = tx.send(());
                                }
                            }
                        }
                        json!({"quests":[raw]})
                    };
                    let body = body.to_string();
                    socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
                }
            });
            let config = Arc::new(
                Config::from_value(&json!({"TOKENS":["offline-test"],"POLL_INTERVAL":0.1}))
                    .unwrap(),
            );
            let views = Arc::new(Mutex::new(Vec::new()));
            let (opened, mut received) = mpsc::unbounded_channel();
            let account = tokio::spawn(run_account(
                api,
                config,
                views.clone(),
                0,
                false,
                None,
                move |target| {
                    opened.send(target.to_string()).unwrap();
                    Ok(())
                },
            ));
            let result = tokio::time::timeout(Duration::from_secs(5), async {
                started_rx.await.unwrap();
                let target = received.recv().await;
                scanned_rx.await.unwrap();
                target
            })
            .await;
            account.abort();
            server.abort();
            let _ = account.await;
            let _ = server.await;
            assert_eq!(
                result
                    .expect("Launch waited for the pending progress response")
                    .as_deref(),
                Some(expected),
                "{task}"
            );
            assert!(received.try_recv().is_err(), "Repeated launch for {task}");
            let rows = views.lock().await;
            assert!(rows[0].quest.enrolled());
            assert!(!rows[0].quest.completed);
        }
    }

    #[tokio::test]
    async fn one_time_scan_never_opens_eligible_activity() {
        let raw = activity_view("ACHIEVEMENT_IN_ACTIVITY").quest.raw;
        let (api, server) = serve(vec![
            (200, json!({"username":"offline"})),
            (200, json!({"quests":[raw]})),
        ])
        .await;
        let config = Arc::new(Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap());
        let views = Arc::new(Mutex::new(Vec::new()));
        run_account(api, config, views, 0, true, None, |_| {
            panic!("--once launched an Activity")
        })
        .await
        .unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn mobile_snapshot_excludes_raw_payloads_and_keeps_stable_controls() {
        let mut row = activity_view("ACHIEVEMENT_IN_ACTIVITY");
        row.quest.raw["private_fixture"] = json!("never-export-this");
        row.paused = true;
        let views = Arc::new(Mutex::new(vec![row]));
        let snapshot = snapshot(&views).await;
        let data = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(data[0]["number"], 1);
        assert_eq!(data[0]["paused"], true);
        assert_eq!(data[0]["completed"], false);
        assert_eq!(data[0]["can_launch"], true);
        assert!(!data.to_string().contains("never-export-this"));
        assert!(data[0].get("raw").is_none());
    }

    #[test]
    fn game_launch_accepts_publisher_https_links_without_allowing_commands() {
        let mut raw = json!({"id":"123","config":{"task_config_v2":{"tasks":{"PLAY_ON_DESKTOP":{"target":900}}},"cta_config":{"link":"https://store.steampowered.com/app/2399830/ARK_Survival_Ascended/"}}});
        let quest = parse_quest(raw.clone()).expect("desktop quest");
        let parsed = quest_launch_target(&quest).expect("publisher link");
        assert_eq!(parsed.scheme(), "https");
        assert_eq!(parsed.host_str(), Some("store.steampowered.com"));
        for link in [
            "javascript:alert(1)",
            "file:///C:/windows/system32/cmd.exe",
            "https://user:pass@store.example/play",
            "https://store.example:8443/play",
            "http://store.example/play",
            "steam://run/123",
        ] {
            raw["config"]["cta_config"]["link"] = json!(link);
            assert!(
                quest_launch_target(&parse_quest(raw.clone()).expect("quest")).is_none(),
                "{link}"
            );
        }
    }

    #[test]
    fn launch_supports_publisher_links_for_other_quest_types() {
        for task in ["WATCH_VIDEO", "PLAY_ON_XBOX", "PLAY_ON_PLAYSTATION"] {
            let raw = json!({"id":"123","config":{"task_config_v2":{"tasks":{task:{"target":900}}},"cta_config":{"link":"https://store.steampowered.com/app/123/"}}});
            let quest = parse_quest(raw).expect("quest");
            assert_eq!(
                quest_launch_target(&quest)
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .as_deref(),
                Some("store.steampowered.com"),
                "{task}"
            );
        }
    }

    #[test]
    fn platform_and_activity_launch_fall_back_to_quest_home() {
        assert!(safe_launch_target("https://discord.com/quest-home").is_some());
        let platform = parse_quest(json!({"id":"123","config":{"task_config_v2":{"tasks":{"ACHIEVEMENT_IN_PLATFORM":{"target":1,"deep_link":"game-example://launch/entity"}}}}})).unwrap();
        assert_eq!(
            quest_launch_target(&platform)
                .map(|url| url.to_string())
                .as_deref(),
            Some("https://discord.com/quest-home")
        );
        let activity = parse_quest(json!({"id":"123","config":{"application":{"id":"not-numeric"},"task_config_v2":{"tasks":{"ACHIEVEMENT_IN_ACTIVITY":{"target":1,"applications":[]}}}}})).unwrap();
        assert_eq!(
            quest_launch_target(&activity)
                .map(|url| url.to_string())
                .as_deref(),
            Some("https://discord.com/quest-home")
        );
    }

    #[test]
    fn launch_rejects_commands_and_untrusted_urls() {
        assert!(safe_launch_target("https://discord.com/activities/123").is_some());
        assert!(safe_launch_target("discord://quests/123").is_some());
        assert!(safe_launch_target("discord://-/quests/123").is_some());
        for link in [
            "https://discord.gg/quest-code",
            "https://discord.com/invite/quest_code",
        ] {
            let raw = json!({"id":"123","config":{"task_config_v2":{"tasks":{"ACHIEVEMENT_IN_PLATFORM":{"target":1,"deep_link":link,"entity_ids":["456"]}}}}});
            let quest = parse_quest(raw).unwrap();
            assert!(quest_launch_target(&quest).is_some());
            assert!(!quest.completed);
        }
        for target in [
            "file:///C:/windows/system32/cmd.exe",
            "https://evil.test/activities/1",
            "https://discord.com@evil.test/activities/1",
            "javascript:alert(1)",
            "steam://run/1",
            "https://discord.com/invite/a/another-path",
            "https://discord.gg/invite%2fevil",
            "https://discord.com/activities/123/anything",
            "https://discord.com/quests/abc",
        ] {
            assert!(safe_launch_target(target).is_none(), "{target}");
            let raw = json!({"id":"123","config":{"task_config_v2":{"tasks":{"ACHIEVEMENT_IN_PLATFORM":{"target":1,"deep_link":target}}}}});
            assert_eq!(
                quest_launch_target(&parse_quest(raw).unwrap())
                    .map(|url| url.to_string())
                    .as_deref(),
                Some("https://discord.com/quest-home"),
                "{target}"
            );
        }
    }

    #[tokio::test]
    async fn platform_status_uses_verified_endpoint_and_server_completion() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = [0; 8192];
            let n = socket.read(&mut bytes).await.unwrap();
            let request = String::from_utf8_lossy(&bytes[..n]);
            assert!(request.starts_with("POST /quests/123/in-platform/check "));
            assert!(!request.contains("stream_key"));
            let body = r#"{"quest_user_status":{"progress":{"ACHIEVEMENT_IN_PLATFORM":{"value":1}},"completed_at":"2026-12-16T12:00:00Z"}}"#;
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
        });
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut quest=parse_quest(json!({"id":"123","config":{"task_config_v2":{"tasks":{"ACHIEVEMENT_IN_PLATFORM":{"target":1,"deep_link":"https://discord.gg/test"}}}},"user_status":{"enrolled_at":"2026-12-16T00:00:00Z"}})).unwrap();
        let mut worker = Worker {
            row: 0,
            next: Instant::now(),
            enrolled: true,
            stream_key: "unused".into(),
        };
        let result = progress(&api, &config, "offline", &mut quest, &mut worker)
            .await
            .unwrap();
        assert!(quest.completed);
        assert_eq!(quest.progress, 1.0);
        assert_eq!(result.0, "done");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn timed_progress_does_not_depend_on_enrollment_route_cooldown() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            for (path, body) in [
                ("/quests/one/enroll", r#"{"retry_after":3000.5}"#),
                (
                    "/quests/two/heartbeat",
                    r#"{"progress":{"PLAY_ON_DESKTOP":{"value":60}}}"#,
                ),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 8192];
                let n = socket.read(&mut bytes).await.unwrap();
                assert!(String::from_utf8_lossy(&bytes[..n]).contains(path));
                let status = if path.ends_with("enroll") { 429 } else { 200 };
                socket.write_all(format!("HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
            }
        });
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut first = parse_quest(
            json!({"id":"one","config":{"task_config":{"tasks":{"WATCH_VIDEO":{"target":60}}}}}),
        )
        .unwrap();
        let mut blocked = Worker {
            row: 0,
            next: Instant::now(),
            enrolled: false,
            stream_key: "test".into(),
        };
        let status = progress(&api, &config, "offline", &mut first, &mut blocked)
            .await
            .unwrap();
        assert!(status.0.starts_with("cooldown"));
        assert!(status.1 > Duration::from_secs(2999));
        assert!(!blocked.enrolled);
        let mut second = parse_quest(json!({"id":"two","config":{"application":{"id":"456"},"task_config":{"tasks":{"PLAY_ON_DESKTOP":{"target":60}}}},"user_status":{"enrolled_at":"2026-12-16T00:00:00Z"}})).unwrap();
        let mut enrolled = Worker {
            row: 1,
            next: Instant::now(),
            enrolled: true,
            stream_key: "test".into(),
        };
        let status = progress(&api, &config, "offline", &mut second, &mut enrolled)
            .await
            .unwrap();
        assert_eq!(status.0, "awaiting confirmation");
        assert_eq!(second.progress, 60.0);
        assert!(!second.completed);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn play_heartbeat_sends_application_id_instead_of_stream_key() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = [0; 8192];
            let n = socket.read(&mut bytes).await.unwrap();
            let request = String::from_utf8_lossy(&bytes[..n]);
            assert!(request.starts_with("POST /quests/123/heartbeat "));
            assert!(request.contains("\"application_id\":\"456\""));
            assert!(!request.contains("stream_key"));
            let body = r#"{"progress":{"PLAY_ACTIVITY":{"value":1}}}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let config = Config::from_value(&json!({"TOKENS":["offline-test"]})).unwrap();
        let mut quest = activity_view("PLAY_ACTIVITY").quest;
        let mut worker = Worker {
            row: 0,
            next: Instant::now(),
            enrolled: true,
            stream_key: "call:wrong:1".into(),
        };
        let result = progress(&api, &config, "offline", &mut quest, &mut worker)
            .await
            .unwrap();
        assert_eq!(result.0, "running");
        assert_eq!(quest.progress, 1.0);
        server.await.unwrap();
    }
}
