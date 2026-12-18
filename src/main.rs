use std::{env, path::PathBuf, process::ExitCode};

use auto_quest::{config::Config, runner};

#[tokio::main]
async fn main() -> ExitCode {
    match entry().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn entry() -> Result<(), String> {
    let mut config = PathBuf::from("config.json");
    let mut check = false;
    let mut once = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "Auto Quest (Rust)\n\nUsage: auto-quest [--config FILE] [--check-config] [--once]\n\n--config FILE   Existing JSON config (default: config.json)\n--check-config  Validate locally without contacting Discord\n--once          Authenticate and scan once, without enrolling, launching or sending progress\n\nAUTO_LAUNCH opens enrolled Activity/platform quests once per run (default: true).\nComplete gameplay or accept invites in Discord; the runner monitors server confirmation.\nDuring a run: number + Enter pauses/resumes; launch <number> opens or retries a supported quest."
                );
                return Ok(());
            }
            "--config" => config = args.next().ok_or("--config requires a file path")?.into(),
            "--check-config" => check = true,
            "--once" => once = true,
            _ => return Err("Unknown argument; use --help".into()),
        }
    }
    let config = Config::load(&config)?;
    if check {
        println!(
            "Config OK: {} account(s), scans every {}s, heartbeat every {}s",
            config.accounts.len(),
            config.poll_interval.as_secs_f64(),
            config.heartbeat_interval.as_secs_f64()
        );
        return Ok(());
    }
    runner::run(config, once).await
}
