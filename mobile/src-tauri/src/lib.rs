use std::sync::Arc;

use auto_quest::{
    config::Config,
    runner::{self, QuestView, Views},
};
use serde_json::Value;
use tauri::State;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex, mpsc, watch};

#[derive(Default)]
struct Session {
    task: Option<tokio::task::JoinHandle<Result<(), String>>>,
    input: Option<mpsc::Sender<String>>,
    views: Views,
    error: Option<String>,
    account_errors: Option<watch::Receiver<Option<String>>>,
    scans: Option<watch::Receiver<Vec<runner::ScanStatus>>>,
    checking: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl Session {
    async fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
        self.input = None;
        self.error = None;
        self.account_errors = None;
        self.scans = None;
    }
}

#[derive(serde::Serialize)]
struct Status {
    running: bool,
    scans: Vec<runner::ScanStatus>,
    logs: Vec<runner::LogEntry>,
    error: Option<String>,
    quests: Vec<QuestView>,
}

fn mobile_config(mut config: Value) -> Result<Config, String> {
    if let Some(object) = config.as_object_mut() {
        object.remove("PROXY");
        if let Some(accounts) = object.get_mut("ACCOUNTS").and_then(Value::as_array_mut) {
            for account in accounts {
                if let Some(account) = account.as_object_mut() {
                    account.remove("proxy");
                }
            }
        }
    }
    Config::from_value(&config)
}

#[tauri::command]
async fn start_runner(
    config: Value,
    app: tauri::AppHandle,
    session: State<'_, Mutex<Session>>,
) -> Result<(), String> {
    let config = mobile_config(config)?;
    let mut session = session.lock().await;
    if session.checking {
        return Err("Wait for the connection check to finish".into());
    }
    if session
        .task
        .as_ref()
        .is_some_and(|task| !task.is_finished())
    {
        return Err("Runner is already active; stop it before starting again".into());
    }
    if let Some(task) = session.task.take() {
        let _ = task.await;
    }
    let (input, receiver) = mpsc::channel(16);
    let (errors, account_errors) = watch::channel(None);
    let (scans, scan_status) =
        watch::channel(vec![runner::ScanStatus::default(); config.accounts.len()]);
    session.scans = Some(scan_status);
    let views: Views = Arc::new(Mutex::new(Vec::new()));
    session.views = views.clone();
    session.input = Some(input);
    session.error = None;
    session.account_errors = Some(account_errors);
    session.task = Some(tokio::spawn(runner::run_controlled(
        config,
        false,
        views,
        receiver,
        move |url| {
            app.opener()
                .open_url(url.as_str(), None::<&str>)
                .map_err(|_| {
                    "Cannot open this quest; check that a browser or Discord is installed".into()
                })
        },
        errors,
        Some(scans),
    )));
    Ok(())
}

#[tauri::command]
async fn check_connection(
    config: Value,
    session: State<'_, Mutex<Session>>,
) -> Result<Vec<runner::ConnectionCheck>, String> {
    let config = mobile_config(config)?;
    {
        let mut session = session.lock().await;
        if session.checking
            || session
                .task
                .as_ref()
                .is_some_and(|task| !task.is_finished())
        {
            return Err("Stop the runner and wait for any connection check to finish first".into());
        }
        session.stop().await;
        session.checking = true;
    }
    let results = runner::check_connection(config).await;
    session.lock().await.checking = false;
    Ok(results)
}

#[tauri::command]
async fn stop_runner(session: State<'_, Mutex<Session>>) -> Result<(), String> {
    session.lock().await.stop().await;
    Ok(())
}

#[tauri::command]
async fn runner_status(session: State<'_, Mutex<Session>>) -> Result<Status, String> {
    let mut session = session.lock().await;
    if session.task.as_ref().is_some_and(|task| task.is_finished()) {
        let result = session.task.take().unwrap().await;
        session.error = match result {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error),
            Err(_) => Some("Runner stopped unexpectedly; start it again".into()),
        };
        session.input = None;
    }
    Ok(Status {
        running: session.task.is_some(),
        scans: session
            .scans
            .as_ref()
            .map(|rx| rx.borrow().clone())
            .unwrap_or_default(),
        logs: runner::recent_logs(),
        error: session.error.clone().or_else(|| {
            session
                .account_errors
                .as_ref()
                .and_then(|errors| errors.borrow().clone())
        }),
        quests: runner::snapshot(&session.views).await,
    })
}

#[tauri::command]
fn clear_debug_logs() {
    runner::clear_logs();
}

#[tauri::command]
async fn control_quest(
    number: usize,
    launch: bool,
    session: State<'_, Mutex<Session>>,
) -> Result<(), String> {
    let session = session.lock().await;
    let rows = session.views.lock().await;
    if number == 0 || number > rows.len() {
        return Err("Quest is no longer available; refresh the list".into());
    }
    drop(rows);
    let input = session.input.as_ref().ok_or("Start the runner first")?;
    let command = if launch {
        format!("launch {number}")
    } else {
        number.to_string()
    };
    input
        .try_send(command)
        .map_err(|_| "Runner is busy; try the control again".into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(Session::default()))
        .invoke_handler(tauri::generate_handler![
            start_runner,
            check_connection,
            stop_runner,
            runner_status,
            clear_debug_logs,
            control_quest
        ])
        .run(tauri::generate_context!())
        .expect("Cannot start Auto Quest");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    #[test]
    fn mobile_imports_ignore_global_and_account_proxies() {
        let config = mobile_config(serde_json::json!({
            "PROXY":"not-a-proxy",
            "ACCOUNTS":[
                {"token":"offline-first", "proxy":"socks5://127.0.0.1:1", "country":"JP"},
                {"token":"offline-second", "proxy":true}
            ],
            "POLL_INTERVAL":75,
            "HEARTBEAT_INTERVAL":25
        }))
        .unwrap();
        assert_eq!(config.accounts.len(), 2);
        assert!(
            config
                .accounts
                .iter()
                .all(|account| account.proxy.is_none())
        );
        assert_eq!(config.accounts[0].token, "offline-first");
        assert_eq!(config.accounts[0].country.as_deref(), Some("JP"));
        assert_eq!(config.poll_interval.as_secs(), 75);
        assert_eq!(config.heartbeat_interval.as_secs(), 25);
        assert!(
            mobile_config(serde_json::json!({"TOKENS":["offline"], "POLL_INTERVAL":0})).is_err()
        );
    }

    struct Cancelled(Option<oneshot::Sender<()>>);

    impl Drop for Cancelled {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }

    #[tokio::test]
    async fn dropping_session_cancels_its_running_task() {
        let (started, ready) = oneshot::channel();
        let (cancelled, stopped) = oneshot::channel();
        let mut session = Session::default();
        session.task = Some(tokio::spawn(async move {
            let _cancelled = Cancelled(Some(cancelled));
            let _ = started.send(());
            std::future::pending().await
        }));
        ready.await.unwrap();
        drop(session);
        tokio::time::timeout(std::time::Duration::from_secs(1), stopped)
            .await
            .expect("Session left the runner detached")
            .unwrap();
    }

    #[tokio::test]
    async fn stop_waits_for_cancellation_and_allows_another_session() {
        let mut session = Session::default();
        for _ in 0..2 {
            let (started, ready) = oneshot::channel();
            let (cancelled, mut stopped) = oneshot::channel();
            let (input, _receiver) = mpsc::channel(16);
            session.input = Some(input);
            session.task = Some(tokio::spawn(async move {
                let _cancelled = Cancelled(Some(cancelled));
                let _ = started.send(());
                std::future::pending().await
            }));
            ready.await.unwrap();
            session.stop().await;
            assert!(session.task.is_none());
            assert!(session.input.is_none());
            assert!(
                stopped.try_recv().is_ok(),
                "Stop returned before cancellation"
            );
        }
    }

    #[tokio::test]
    async fn stopping_clears_old_account_errors_for_connection_rechecks() {
        let mut session = Session::default();
        let (_errors, observed) = watch::channel(Some("Old login rejection".to_owned()));
        session.error = Some("Old task failure".into());
        session.account_errors = Some(observed);
        session.stop().await;
        assert!(session.error.is_none());
        assert!(session.account_errors.is_none());
    }
}
