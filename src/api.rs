use std::{collections::HashMap, sync::Arc, time::Duration};

#[cfg(not(feature = "mobile"))]
use base64::{Engine, engine::general_purpose::STANDARD};
#[cfg(not(feature = "mobile"))]
use reqwest::Proxy;
#[cfg(feature = "mobile")]
use reqwest::header::USER_AGENT;
use reqwest::{
    Client, Method,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
};
use serde_json::Value;
#[cfg(any(test, not(feature = "mobile")))]
use serde_json::json;
use tokio::{sync::Mutex, time::Instant};

#[cfg(not(feature = "mobile"))]
use crate::identity::{self, Identity};
use crate::{config::Account, rate_limit::RateLimits};

const DISCORD_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9175 Chrome/128.0.6613.186 Electron/32.2.7 Safari/537.36";

pub enum Outcome {
    Data(Value),
    Deferred(Duration),
    Rejected(ApiRejection),
}

#[derive(Debug)]
pub struct ApiRejection {
    pub status: u16,
    pub code: Option<i64>,
    pub message: Option<String>,
    pub method: String,
    pub route: String,
}

impl ApiRejection {
    pub fn diagnostic(&self) -> String {
        let mut detail = format!("HTTP {} {} {}", self.status, self.method, self.route);
        if let Some(code) = self.code {
            detail.push_str(&format!(" (Discord code {code})"));
        }
        if let Some(message) = &self.message {
            detail.push_str(": ");
            detail.push_str(message);
        }
        detail
    }

    pub fn diagnostic_for_quest(&self, quest_id: &str) -> String {
        self.diagnostic().replace(quest_id, "[redacted quest id]")
    }
}

fn safe_route(path: &str) -> String {
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let segments: Vec<_> = path.split('/').collect();
    segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            if index > 0 && segments[index - 1] == "quests" && *segment != "@me" {
                ":id"
            } else {
                *segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn looks_like_discord_token(value: &str) -> bool {
    let value = value.trim_matches('.');
    if let Some(token) = value.strip_prefix("mfa.") {
        return token.len() >= 40
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
    }
    let mut parts = value.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(second) = parts.next() else {
        return false;
    };
    let Some(third) = parts.next() else {
        return false;
    };
    parts.next().is_none()
        && first.len() >= 20
        && second.len() >= 5
        && third.len() >= 20
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn safe_error_message(body: &Value) -> Option<String> {
    let message = body.get("message")?.as_str()?;
    let safe = safe_diagnostic(message, 240);
    (!safe.trim().is_empty()).then_some(safe)
}

pub(crate) fn safe_diagnostic(value: &str, max_chars: usize) -> String {
    let mut safe = String::new();
    let mut remaining = max_chars;
    let separator = |character: char| {
        !(character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.'))
    };
    for part in value.split_inclusive(separator) {
        let word = part.trim_end_matches(separator);
        let redacted = if looks_like_discord_token(word) {
            "[redacted token]"
        } else if word
            .split(|character: char| !character.is_ascii_digit())
            .any(|digits| digits.len() >= 16)
        {
            "[redacted id]"
        } else {
            word
        };
        // Inspect the complete word before truncating so a token cannot leak a prefix.
        for character in redacted.chars().chain(part[word.len()..].chars()) {
            if remaining == 0 {
                return safe;
            }
            safe.push(if character.is_control() {
                ' '
            } else {
                character
            });
            remaining -= 1;
        }
    }
    safe
}

pub struct Api {
    client: Client,
    base: String,
    limits: Mutex<RateLimits>,
    request_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl Api {
    #[cfg(test)]
    pub(crate) fn for_test(base: String) -> Self {
        Self {
            client: Client::builder().no_proxy().build().unwrap(),
            base,
            limits: Mutex::new(RateLimits::default()),
            request_locks: Mutex::new(HashMap::new()),
        }
    }
    #[cfg(feature = "mobile")]
    pub fn new(account: &Account, _build: u64) -> Result<Self, String> {
        let mut headers = HeaderMap::new();
        let mut authorization = HeaderValue::from_bytes(account.token.as_bytes())
            .map_err(|_| "Invalid token header")?;
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
        // Desktop client metadata can revoke a browser session token.
        Ok(Self {
            client: Client::builder()
                .no_proxy()
                .default_headers(headers)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|_| "Cannot initialize HTTP client")?,
            base: "https://discord.com/api/v9".into(),
            limits: Mutex::new(RateLimits::default()),
            request_locks: Mutex::new(HashMap::new()),
        })
    }

    #[cfg(not(feature = "mobile"))]
    pub fn new(account: &Account, build: u64) -> Result<Self, String> {
        Self::new_with_identity(
            account,
            build,
            &identity::configured(account.country.as_deref()),
        )
    }

    pub async fn with_identity(account: &Account, build: u64) -> Result<Self, String> {
        #[cfg(feature = "mobile")]
        {
            Self::new(account, build)
        }
        #[cfg(not(feature = "mobile"))]
        {
            let identity =
                identity::resolve(account.proxy.as_ref(), account.country.as_deref()).await;
            Self::new_with_identity(account, build, &identity)
        }
    }

    #[cfg(not(feature = "mobile"))]
    fn new_with_identity(
        account: &Account,
        build: u64,
        identity: &Identity,
    ) -> Result<Self, String> {
        let user_agent = DISCORD_USER_AGENT;
        let mut headers = HeaderMap::new();
        let mut authorization = HeaderValue::from_bytes(account.token.as_bytes())
            .map_err(|_| "Invalid token header")?;
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
        headers.insert("origin", HeaderValue::from_static("https://discord.com"));
        headers.insert(
            "referer",
            HeaderValue::from_static("https://discord.com/channels/@me"),
        );
        headers.insert(
            "accept-language",
            HeaderValue::from_str(&format!("{},en;q=0.9", identity.locale))
                .map_err(|_| "Invalid identity locale")?,
        );
        headers.insert(
            "x-discord-locale",
            HeaderValue::from_str(&identity.locale).map_err(|_| "Invalid identity locale")?,
        );
        headers.insert(
            "x-discord-timezone",
            HeaderValue::from_str(&identity.timezone).map_err(|_| "Invalid identity timezone")?,
        );
        let properties = STANDARD.encode(json!({
            "os":"Windows", "browser":"Discord Client", "release_channel":"stable",
            "client_version":"1.0.9175", "os_version":"10.0.26100", "os_arch":"x64", "app_arch":"x64",
            "system_locale":identity.locale, "client_build_number":build, "native_build_number":59498,
            "browser_user_agent":user_agent, "browser_version":"32.2.7",
            "client_event_source":null,
        }).to_string());
        headers.insert(
            "x-super-properties",
            HeaderValue::from_str(&properties).map_err(|_| "Invalid client properties")?,
        );
        let mut builder = Client::builder()
            .default_headers(headers)
            .user_agent(user_agent)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30));
        if let Some(proxy) = &account.proxy {
            if let Some(url) = proxy.as_str() {
                builder =
                    builder.proxy(Proxy::all(url).map_err(|_| "Invalid proxy configuration")?);
            } else if let Some(map) = proxy.as_object() {
                for (scheme, value) in map {
                    let Some(url) = value.as_str() else {
                        return Err("Invalid proxy configuration".into());
                    };
                    let proxy = match scheme.as_str() {
                        "http" => Proxy::http(url),
                        "https" => Proxy::https(url),
                        _ => return Err("Proxy map must use http/https keys".into()),
                    }
                    .map_err(|_| "Invalid proxy configuration")?;
                    builder = builder.proxy(proxy);
                }
            }
        }
        Ok(Self {
            client: builder
                .build()
                .map_err(|_| "Cannot initialize HTTP client")?,
            base: "https://discord.com/api/v9".into(),
            limits: Mutex::new(RateLimits::default()),
            request_locks: Mutex::new(HashMap::new()),
        })
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        payload: Option<&Value>,
    ) -> Result<Outcome, String> {
        let lock = self
            .request_locks
            .lock()
            .await
            .entry(crate::rate_limit::route(method.as_str(), path))
            .or_default()
            .clone();
        let _request = lock.lock().await;
        if let Some(remaining) =
            self.limits
                .lock()
                .await
                .remaining(method.as_str(), path, Instant::now())
        {
            return Ok(Outcome::Deferred(remaining));
        }
        let mut request = self
            .client
            .request(method.clone(), format!("{}{path}", self.base));
        #[cfg(feature = "mobile")]
        if method == Method::POST && path.ends_with("/heartbeat") {
            request = request.header(USER_AGENT, DISCORD_USER_AGENT);
        }
        if let Some(payload) = payload {
            request = request.json(payload);
        }
        let mut response = request.send().await.map_err(|error| {
            if error.is_timeout() {
                "Discord request timed out"
            } else {
                "Discord connection failed"
            }
            .to_owned()
        })?;
        let status = response.status().as_u16();
        let method_name = method.as_str().to_owned();
        let route = safe_route(path);
        let headers = response.headers().clone();
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Cannot read Discord response")?
        {
            if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
                return Err("Discord response too large".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let parsed = serde_json::from_slice(&bytes);
        let body = parsed.as_ref().unwrap_or(&Value::Null);
        let delay = self.limits.lock().await.observe(
            method.as_str(),
            path,
            status,
            &headers,
            body,
            Instant::now(),
        );
        if status == 429 {
            return Ok(Outcome::Deferred(delay.unwrap_or(Duration::from_secs(60))));
        }
        if !(200..300).contains(&status) {
            return Ok(Outcome::Rejected(ApiRejection {
                status,
                code: body.get("code").and_then(Value::as_i64),
                message: safe_error_message(body),
                method: method_name,
                route,
            }));
        }
        if status == 204 {
            return Ok(Outcome::Data(Value::Null));
        }
        parsed
            .map(Outcome::Data)
            .map_err(|_| "Discord returned invalid JSON".into())
    }
}

#[cfg(feature = "mobile")]
pub async fn build_number() -> u64 {
    0
}

#[cfg(not(feature = "mobile"))]
pub async fn build_number() -> u64 {
    let Ok(client) = Client::builder().timeout(Duration::from_secs(8)).build() else {
        return 504649;
    };
    let Ok(response) = client.get("https://discord.com/app").send().await else {
        return 504649;
    };
    let Ok(page) = response.text().await else {
        return 504649;
    };
    let scripts: Vec<_> = page
        .split("src=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter(|s| s.starts_with("/assets/") && s.ends_with(".js"))
        .collect();
    for source in scripts.into_iter().rev().take(5) {
        let Ok(response) = client
            .get(format!("https://discord.com{source}"))
            .send()
            .await
        else {
            continue;
        };
        let Ok(script) = response.text().await else {
            continue;
        };
        if let Some(tail) = script.split("buildNumber").nth(1) {
            let number: String = tail
                .trim_start_matches(['"', '\'', ':', ' '])
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(number) = number.parse() {
                return number;
            }
        }
    }
    504649
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn rejection_messages_redact_tokens_even_with_sentence_punctuation() {
        let token = format!("{}.{}.{}", "A".repeat(24), "B".repeat(6), "C".repeat(38));
        let mfa = format!("mfa.{}", "D".repeat(80));
        for credential in [token, mfa] {
            let message = safe_error_message(&json!({
                "message": format!("Unauthorized: {credential}."),
                "authorization": "must never be retained"
            }))
            .unwrap();
            assert!(!message.contains(&credential), "Token leaked in diagnostic");
            assert!(message.contains("Unauthorized") && message.contains("[redacted token]"));
        }
    }

    #[test]
    fn rejection_messages_mask_identifiers_and_bound_clean_text() {
        let message = safe_error_message(&json!({
            "message": format!("Quest 1234567890123456789\nUnauthorized\u{1b} {}", "界".repeat(300))
        }))
        .unwrap();
        assert!(!message.contains("1234567890123456789"));
        assert!(!message.chars().any(char::is_control));
        assert_eq!(message.chars().count(), 240);
        assert!(safe_error_message(&json!({"detail":"private body"})).is_none());
    }

    #[test]
    fn rejection_routes_remove_quest_ids_and_queries() {
        assert_eq!(
            safe_route("/quests/1234567890123456789/heartbeat?token=private"),
            "/quests/:id/heartbeat"
        );
        assert_eq!(safe_route("/quests/@me"), "/quests/@me");
        assert_eq!(safe_route("/users/@me"), "/users/@me");
    }

    #[test]
    fn rejection_diagnostic_masks_the_current_quest_id_in_response_text() {
        let rejection = ApiRejection {
            status: 401,
            code: Some(40001),
            message: Some("Quest abc123 unavailable".into()),
            method: "POST".into(),
            route: "/quests/:id/heartbeat".into(),
        };
        let diagnostic = rejection.diagnostic_for_quest("abc123");
        assert!(!diagnostic.contains("abc123"));
        assert!(diagnostic.contains("[redacted quest id]"));
    }

    #[tokio::test]
    async fn rejection_diagnostic_preserves_only_safe_structured_details() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::for_test(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            let body = r#"{"code":40001,"message":"Unauthorized","token":"private-response-value","errors":{"detail":"private nested data"}}"#;
            socket.write_all(format!("HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nAuthorization: private-response-header\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
        });
        let Outcome::Rejected(rejection) = api
            .request(
                Method::POST,
                "/quests/1234567890123456789/heartbeat",
                Some(&json!({"private-request":"value"})),
            )
            .await
            .unwrap()
        else {
            panic!("Expected HTTP rejection");
        };
        assert_eq!(rejection.status, 401);
        assert_eq!(rejection.code, Some(40001));
        assert_eq!(
            rejection.diagnostic(),
            "HTTP 401 POST /quests/:id/heartbeat (Discord code 40001): Unauthorized"
        );
        server.await.unwrap();
    }

    #[cfg(feature = "mobile")]
    #[tokio::test]
    async fn mobile_requests_use_direct_connections_without_desktop_identity() {
        for proxy in [None, Some(json!("http://127.0.0.1:1"))] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut api = Api::with_identity(
                &Account {
                    token: "offline-test".into(),
                    proxy,
                    country: Some("JP".into()),
                },
                695694,
            )
            .await
            .unwrap();
            api.base = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                for path in ["/users/@me", "/quests/@me"] {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut bytes = Vec::new();
                    while !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                        let mut chunk = [0; 4096];
                        let count = socket.read(&mut chunk).await.unwrap();
                        assert!(count > 0);
                        bytes.extend_from_slice(&chunk[..count]);
                    }
                    socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").await.unwrap();
                    let request = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
                    assert!(request.starts_with(&format!("get {path} ")));
                    assert!(request.contains("\r\nauthorization: offline-test\r\n"));
                    assert!(!request.contains("\r\nuser-agent:"));
                    for header in [
                        "x-super-properties",
                        "x-discord-locale",
                        "x-discord-timezone",
                        "origin",
                        "referer",
                    ] {
                        assert!(
                            !request.contains(&format!("\r\n{header}:")),
                            "Mobile sent {header}"
                        );
                    }
                }
            });
            for path in ["/users/@me", "/quests/@me"] {
                assert!(matches!(
                    api.request(Method::GET, path, None).await.unwrap(),
                    Outcome::Data(_)
                ));
            }
            server.await.unwrap();
        }
    }

    #[cfg(feature = "mobile")]
    #[tokio::test]
    async fn mobile_heartbeat_includes_electron_user_agent_without_desktop_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut api = Api::new(
            &Account {
                token: "offline-test".into(),
                proxy: None,
                country: None,
            },
            0,
        )
        .unwrap();
        api.base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            while !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                let mut chunk = [0; 4096];
                let count = socket.read(&mut chunk).await.unwrap();
                assert!(count > 0);
                bytes.extend_from_slice(&chunk[..count]);
            }
            let request = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
            assert!(request.starts_with("post /quests/quest/heartbeat "));
            assert!(request.contains("\r\nuser-agent:"));
            assert!(request.contains("electron/"));
            assert!(!request.contains("\r\nx-super-properties:"));
            assert!(!request.contains("\r\nx-discord-locale:"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .await
                .unwrap();
        });
        assert!(matches!(
            api.request(
                Method::POST,
                "/quests/quest/heartbeat",
                Some(&json!({"application_id":"456","terminal":false})),
            )
            .await
            .unwrap(),
            Outcome::Data(_)
        ));
        server.await.unwrap();
    }

    #[cfg(not(feature = "mobile"))]
    #[tokio::test]
    async fn client_properties_match_headers_across_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut api = Api::new_with_identity(
            &Account {
                token: "offline-test".into(),
                proxy: None,
                country: None,
            },
            695694,
            &Identity {
                locale: "en-US".into(),
                timezone: "Asia/Bangkok".into(),
                country: None,
            },
        )
        .unwrap();
        api.base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut identities = Vec::new();
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                while !data.windows(4).any(|part| part == b"\r\n\r\n") {
                    let mut chunk = [0; 4096];
                    let count = socket.read(&mut chunk).await.unwrap();
                    assert!(count > 0);
                    data.extend_from_slice(&chunk[..count]);
                }
                let request = String::from_utf8(data).unwrap();
                let header = |name: &str| {
                    request
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(key, _)| key.eq_ignore_ascii_case(name))
                        .unwrap()
                        .1
                        .trim()
                        .to_owned()
                };
                let properties: Value =
                    serde_json::from_slice(&STANDARD.decode(header("x-super-properties")).unwrap())
                        .unwrap();
                identities.push((
                    properties,
                    header("user-agent"),
                    header("x-discord-locale"),
                    header("x-discord-timezone"),
                ));
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").await.unwrap();
            }
            identities
        });
        for route in ["/users/@me", "/quests/@me"] {
            assert!(matches!(
                api.request(Method::GET, route, None).await.unwrap(),
                Outcome::Data(_)
            ));
        }
        let identities = server.await.unwrap();
        assert_eq!(identities[0], identities[1]);
        let (properties, user_agent, locale, timezone) = &identities[0];
        assert_eq!(properties["browser_user_agent"], user_agent.as_str());
        let version = properties["browser_version"]
            .as_str()
            .expect("browser version");
        assert!(user_agent.contains(&format!("Electron/{version}")));
        assert_eq!(properties["system_locale"], locale.as_str());
        assert_eq!(timezone, "Asia/Bangkok");
    }

    #[tokio::test]
    async fn deferred_enrollment_never_sends_a_second_request_and_fetch_still_runs() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        let server = tokio::spawn(async move {
            for (status, body) in [
                (429, r#"{"retry_after":3000.5}"#),
                (200, r#"{"quests":[]}"#),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = [0_u8; 4096];
                let n = socket.read(&mut data).await.unwrap();
                assert!(n > 0);
                seen.fetch_add(1, Ordering::SeqCst);
                let wire = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(wire.as_bytes()).await.unwrap();
            }
        });
        let api = Api {
            client: Client::builder().no_proxy().build().unwrap(),
            base,
            limits: Mutex::new(RateLimits::default()),
            request_locks: Mutex::new(HashMap::new()),
        };
        assert!(matches!(
            api.request(Method::POST, "/quests/1/enroll", None)
                .await
                .unwrap(),
            Outcome::Deferred(_)
        ));
        assert!(matches!(
            api.request(Method::POST, "/quests/2/enroll", None)
                .await
                .unwrap(),
            Outcome::Deferred(_)
        ));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(matches!(
            api.request(Method::GET, "/quests/@me", None).await.unwrap(),
            Outcome::Data(_)
        ));
        server.await.unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
