use std::{fs, path::Path, time::Duration};

use serde_json::Value;

pub struct Config {
    pub accounts: Vec<Account>,
    pub poll_interval: Duration,
    pub heartbeat_interval: Duration,
    pub auto_accept: bool,
    pub auto_launch: bool,
    pub log_progress: bool,
    pub debug: bool,
}

pub struct Account {
    pub token: String,
    pub proxy: Option<Value>,
    pub country: Option<String>,
}

impl Config {
    pub fn from_value(v: &Value) -> Result<Self, String> {
        if !v.is_object() {
            return Err("Configuration must be a JSON object".into());
        }
        let global_proxy = parse_proxy(v.get("PROXY"), "PROXY")?;
        let (entries, field) = match v.get("ACCOUNTS") {
            Some(Value::Array(entries)) => (entries.as_slice(), "ACCOUNTS"),
            None | Some(Value::Null) => match v.get("TOKENS") {
                Some(Value::Array(entries)) => (entries.as_slice(), "TOKENS"),
                None | Some(Value::Null) => match v.get("TOKEN_DISCORD") {
                    None | Some(Value::Null) => (&[][..], "TOKEN_DISCORD"),
                    Some(token) => (std::slice::from_ref(token), "TOKEN_DISCORD"),
                },
                Some(_) => return Err("TOKENS must be an array of strings".into()),
            },
            Some(_) => return Err("ACCOUNTS must be an array of strings or account objects".into()),
        };
        let mut accounts = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let (token, proxy, country) = match entry {
                Value::String(token) => (token, global_proxy.clone(), None),
                Value::Object(account) if field == "ACCOUNTS" => {
                    let token = match account.get("token") {
                        None | Some(Value::Null) => continue,
                        Some(Value::String(token)) => token,
                        Some(_) => return Err(format!("ACCOUNTS[{index}].token must be a string")),
                    };
                    if token.trim().is_empty() {
                        continue;
                    }
                    let proxy = parse_proxy(account.get("proxy"), "Account proxy")?
                        .or_else(|| global_proxy.clone());
                    let country = match account.get("country") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(country)) if country.is_empty() => None,
                        Some(Value::String(country)) => Some(country.clone()),
                        Some(_) => {
                            return Err(format!("ACCOUNTS[{index}].country must be a string"));
                        }
                    };
                    (token, proxy, country)
                }
                _ => return Err(format!("{field}[{index}] has an invalid account type")),
            };
            if !token.trim().is_empty() {
                reqwest::header::HeaderValue::from_bytes(token.trim().as_bytes())
                    .map_err(|_| "Invalid token header".to_owned())?;
                accounts.push(Account {
                    token: token.trim().to_owned(),
                    proxy,
                    country,
                });
            }
        }
        if accounts.is_empty() {
            return Err("No accounts configured; provide ACCOUNTS, TOKENS or TOKEN_DISCORD".into());
        }
        Ok(Self {
            accounts,
            poll_interval: parse_interval(v, "POLL_INTERVAL", 60)?,
            heartbeat_interval: parse_interval(v, "HEARTBEAT_INTERVAL", 20)?,
            auto_accept: parse_bool(v, "AUTO_ACCEPT", true)?,
            auto_launch: parse_bool(v, "AUTO_LAUNCH", true)?,
            log_progress: parse_bool(v, "LOG_PROGRESS", true)?,
            debug: parse_bool(v, "DEBUG", false)?,
        })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|_| "Cannot read configuration file".to_owned())?;
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        let value = serde_json::from_slice(bytes)
            .map_err(|_| "Configuration file contains invalid JSON or UTF-8".to_owned())?;
        Self::from_value(&value)
    }
}

fn parse_proxy(value: Option<&Value>, field: &str) -> Result<Option<Value>, String> {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Ok(None),
        Some(Value::String(proxy)) if proxy.is_empty() => Ok(None),
        Some(Value::String(proxy)) => {
            validate_proxy(proxy)?;
            Ok(value.cloned())
        }
        Some(Value::Object(map)) if map.is_empty() => Ok(None),
        Some(Value::Object(map))
            if map.iter().all(|(key, value)| {
                matches!(key.as_str(), "http" | "https") && value.is_string()
            }) =>
        {
            for url in map.values().filter_map(Value::as_str) {
                validate_proxy(url)?;
            }
            Ok(value.cloned())
        }
        _ => Err(format!(
            "{field} must be a proxy string or an http/https map of strings"
        )),
    }
}

fn validate_proxy(raw: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(raw).map_err(|_| "Invalid proxy URL")?;
    if !matches!(
        url.scheme(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Invalid proxy URL".into());
    }
    Ok(())
}

fn parse_interval(v: &Value, field: &str, default: u64) -> Result<Duration, String> {
    let Some(value) = v.get(field) else {
        return Ok(Duration::from_secs(default));
    };
    value
        .as_f64()
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| {
            format!("{field} must be positive finite seconds representable as a Duration")
        })
}

fn parse_bool(v: &Value, field: &str, default: bool) -> Result<bool, String> {
    match v.get(field) {
        None => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(format!("{field} must be a boolean")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn account_schemas_share_defaults_and_global_proxy() {
        for mut value in [
            json!({"ACCOUNTS": ["  fixture-token  "]}),
            json!({"ACCOUNTS": [{"token": "  fixture-token  "}]}),
            json!({"TOKENS": ["  fixture-token  "]}),
            json!({"TOKEN_DISCORD": "  fixture-token  "}),
        ] {
            value["PROXY"] = json!("http://proxy.example:8080");
            let config = Config::from_value(&value).expect("valid account schema");
            assert_eq!(config.accounts.len(), 1);
            assert_eq!(config.accounts[0].token, "fixture-token");
            assert_eq!(
                config.accounts[0].proxy,
                Some(json!("http://proxy.example:8080"))
            );
            assert_eq!(config.accounts[0].country, None);
            assert_eq!(config.poll_interval, Duration::from_secs(60));
            assert_eq!(config.heartbeat_interval, Duration::from_secs(20));
            assert!(config.auto_accept);
            assert!(config.auto_launch);
            assert!(config.log_progress);
            assert!(!config.debug);
        }
    }

    #[test]
    fn preferred_accounts_preserve_order_and_skip_empty_tokens() {
        let config = Config::from_value(&json!({
            "ACCOUNTS": [" ", {"token": ""}, {}, {"token": null}, " first ", {"token": " second "}],
            "TOKENS": ["ignored-legacy"],
            "TOKEN_DISCORD": "ignored-single"
        }))
        .expect("preferred accounts");
        assert_eq!(
            config
                .accounts
                .iter()
                .map(|a| a.token.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );

        let config = Config::from_value(&json!({
            "ACCOUNTS": null, "TOKENS": ["legacy"], "TOKEN_DISCORD": "ignored-single"
        }))
        .expect("legacy fallback");
        assert_eq!(config.accounts[0].token, "legacy");

        let config = Config::from_value(&json!({"TOKENS": null, "TOKEN_DISCORD": "single"}))
            .expect("single-token fallback");
        assert_eq!(config.accounts[0].token, "single");
    }

    #[test]
    fn empty_account_lists_do_not_fall_back_to_legacy_credentials() {
        for value in [
            json!({}),
            json!({"ACCOUNTS": [], "TOKENS": ["ignored"]}),
            json!({"TOKENS": [], "TOKEN_DISCORD": "ignored"}),
            json!({"ACCOUNTS": [" ", {}, {"token": null}]}),
            json!({"TOKENS": [" "]}),
            json!({"TOKEN_DISCORD": null}),
        ] {
            let error = Config::from_value(&value)
                .err()
                .expect("no usable accounts");
            assert!(error.to_lowercase().contains("account"));
        }
    }

    #[test]
    fn account_proxy_falls_back_to_global_http_https_mapping() {
        let global =
            json!({"http": "http://proxy.example:8080", "https": "socks5://proxy.example:1080"});
        let config = Config::from_value(&json!({
            "PROXY": global,
            "ACCOUNTS": [
                "first",
                {"token": "second"},
                {"token": "third", "proxy": null, "country": ""},
                {"token": "fourth", "proxy": ""},
                {"token": "fifth", "proxy": {}},
                {"token": "sixth", "proxy": "http://override.example:8080", "country": "JP"},
                {"token": "seventh", "proxy": {"https": "http://other.example:8080"}}
            ]
        }))
        .expect("proxy fallback");
        assert_eq!(config.accounts.len(), 7);
        for account in &config.accounts[..5] {
            assert_eq!(account.proxy.as_ref(), Some(&global));
            assert_eq!(account.country, None);
        }
        assert_eq!(
            config.accounts[5].proxy,
            Some(json!("http://override.example:8080"))
        );
        assert_eq!(config.accounts[5].country.as_deref(), Some("JP"));
        assert_eq!(
            config.accounts[6].proxy,
            Some(json!({"https": "http://other.example:8080"}))
        );
    }

    #[test]
    fn empty_global_proxy_means_no_proxy() {
        for proxy in [Value::Null, json!(false), json!(""), json!({})] {
            let config = Config::from_value(&json!({"TOKEN_DISCORD": "fixture", "PROXY": proxy}))
                .expect("empty proxy");
            assert_eq!(config.accounts[0].proxy, None);
        }
    }

    #[test]
    fn fractional_intervals_and_boolean_options_are_preserved() {
        let config = Config::from_value(&json!({
            "TOKEN_DISCORD": "fixture",
            "POLL_INTERVAL": 0.125, "HEARTBEAT_INTERVAL": 1.5,
            "AUTO_ACCEPT": false, "AUTO_LAUNCH": false, "LOG_PROGRESS": false, "DEBUG": true
        }))
        .expect("explicit options");
        assert_eq!(config.poll_interval, Duration::from_millis(125));
        assert_eq!(config.heartbeat_interval, Duration::from_millis(1500));
        assert!(!config.auto_accept);
        assert!(!config.auto_launch);
        assert!(!config.log_progress);
        assert!(config.debug);
    }

    #[test]
    fn invalid_intervals_are_errors_instead_of_panics() {
        for field in ["POLL_INTERVAL", "HEARTBEAT_INTERVAL"] {
            for invalid in [
                json!(0),
                json!(-1),
                json!(true),
                json!(false),
                Value::Null,
                json!("60"),
                json!([]),
                json!({}),
                json!(1e300),
                json!(1e-12),
            ] {
                let mut value = json!({"TOKEN_DISCORD": "fixture"});
                value[field] = invalid;
                let error = Config::from_value(&value).err().expect("invalid interval");
                assert!(error.contains(field));
            }
        }
    }

    #[test]
    fn malformed_config_types_are_explicit_errors() {
        for value in [
            Value::Null,
            json!([]),
            json!("fixture-secret"),
            json!(true),
            json!({"ACCOUNTS": {}, "TOKEN_DISCORD": "fixture-secret"}),
            json!({"ACCOUNTS": [42]}),
            json!({"ACCOUNTS": [{"token": true}]}),
            json!({"ACCOUNTS": [{"token": "fixture-secret", "country": 7}]}),
            json!({"TOKENS": "fixture-secret"}),
            json!({"TOKENS": [false]}),
            json!({"TOKEN_DISCORD": 42}),
        ] {
            let error = Config::from_value(&value)
                .err()
                .expect("invalid configuration type");
            assert!(!error.is_empty());
            assert!(!error.contains("fixture-secret"));
        }
        for field in ["AUTO_ACCEPT", "AUTO_LAUNCH", "LOG_PROGRESS", "DEBUG"] {
            for invalid in [Value::Null, json!(0), json!("false"), json!([])] {
                let mut value = json!({"TOKEN_DISCORD": "fixture-secret"});
                value[field] = invalid;
                let error = Config::from_value(&value)
                    .err()
                    .expect("invalid boolean option");
                assert!(error.contains(field));
                assert!(!error.contains("fixture-secret"));
            }
        }
    }

    #[test]
    fn invalid_proxy_types_do_not_expose_credentials() {
        for proxy in [
            json!(true),
            json!(42),
            json!([]),
            json!({"https": 42}),
            json!({"ftp": "http://fixture-secret@proxy.example"}),
        ] {
            for value in [
                json!({"TOKEN_DISCORD": "fixture-secret", "PROXY": proxy}),
                json!({"ACCOUNTS": [{"token": "fixture-secret", "proxy": proxy}]}),
            ] {
                let error = Config::from_value(&value).err().expect("invalid proxy");
                assert!(error.to_lowercase().contains("proxy"));
                assert!(!error.contains("fixture-secret"));
            }
        }
    }

    #[test]
    fn local_validation_rejects_invalid_transport_settings() {
        for proxy in ["file:///invalid", "http://", "not-a-proxy"] {
            let result = Config::from_value(&json!({"TOKENS":["fixture"],"PROXY":proxy}));
            assert!(result.is_err(), "invalid proxy accepted");
        }
        assert!(Config::from_value(&json!({"TOKENS":["fixture\r\nheader: bad"]})).is_err());
    }

    #[test]
    fn load_supports_utf8_bom_and_reports_bad_files_without_modifying_them() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "auto-quest-config-{}-{unique}.json",
            std::process::id()
        ));
        let body = "{\"TOKEN_DISCORD\":\"  fixture-tokén  \"}";
        for prefix in ["", "\u{feff}"] {
            let bytes = format!("{prefix}{body}").into_bytes();
            fs::write(&path, &bytes).expect("write temporary fixture");
            let config = Config::load(&path).expect("UTF-8 configuration");
            assert_eq!(config.accounts[0].token, "fixture-tokén");
            assert_eq!(fs::read(&path).expect("unchanged fixture"), bytes);
        }
        for bytes in [
            b"{\"TOKEN_DISCORD\":\"fixture-secret\",\"bad\":fixture-secret}".as_slice(),
            b"{\"TOKEN_DISCORD\":\"fixture-secret\",\"POLL_INTERVAL\":NaN}".as_slice(),
            b"{\"TOKEN_DISCORD\":\"fixture-secret\",\"POLL_INTERVAL\":Infinity}".as_slice(),
            b"{\"TOKEN_DISCORD\":\"fixture-secret\",\"POLL_INTERVAL\":1e309}".as_slice(),
            b"{\"TOKEN_DISCORD\":\"\xff\"}".as_slice(),
        ] {
            fs::write(&path, bytes).expect("write invalid fixture");
            let error = Config::load(&path).err().expect("invalid config file");
            assert!(!error.contains("fixture-secret"));
            assert_eq!(fs::read(&path).expect("unchanged fixture"), bytes);
        }
        fs::remove_file(&path).expect("remove temporary fixture");
        assert!(Config::load(&path).is_err());
    }
}
