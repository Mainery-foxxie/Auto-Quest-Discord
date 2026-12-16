use std::{sync::OnceLock, time::Duration};

use rand::Rng;
use reqwest::{Client, Proxy};
use serde_json::Value;

pub struct Identity {
    pub locale: String,
    pub timezone: String,
    pub country: Option<String>,
}

fn session() -> &'static (&'static str, &'static str) {
    static SESSION: OnceLock<(&str, &str)> = OnceLock::new();
    SESSION.get_or_init(|| {
        let locales = ["en-US", "en-GB", "en-CA", "en-AU"];
        let timezones = [
            "America/New_York",
            "America/Chicago",
            "America/Denver",
            "America/Los_Angeles",
            "America/Toronto",
            "Europe/London",
            "Europe/Paris",
            "Europe/Berlin",
        ];
        let mut rng = rand::rng();
        (
            locales[rng.random_range(0..locales.len())],
            timezones[rng.random_range(0..timezones.len())],
        )
    })
}

pub fn locale(country: &str) -> &'static str {
    match country.trim().to_ascii_uppercase().as_str() {
        "US" => "en-US",
        "GB" => "en-GB",
        "CA" => "en-CA",
        "AU" => "en-AU",
        "NZ" => "en-NZ",
        "IE" => "en-IE",
        "IN" => "en-IN",
        "SG" => "en-SG",
        "PH" => "en-PH",
        "MY" => "en-MY",
        "DE" => "de",
        "FR" => "fr",
        "ES" => "es-ES",
        "IT" => "it",
        "NL" => "nl",
        "PL" => "pl",
        "PT" => "pt-PT",
        "BR" => "pt-BR",
        "MX" => "es-MX",
        "AR" => "es-AR",
        "CL" => "es-CL",
        "JP" => "ja",
        "KR" => "ko",
        "TW" => "zh-TW",
        "HK" => "zh-HK",
        "CN" => "zh-CN",
        "TR" => "tr",
        "RU" => "ru",
        "UA" => "uk",
        "ID" => "id",
        "TH" => "th",
        "VN" => "vi",
        "SE" => "sv-SE",
        "NO" => "nb-NO",
        "DK" => "da",
        "FI" => "fi",
        "CZ" => "cs",
        "HU" => "hu",
        "RO" => "ro",
        "GR" => "el",
        "IL" => "he",
        "SA" | "AE" | "EG" => "ar",
        "ZA" => "en-ZA",
        "NG" => "en-NG",
        "PK" => "en-PK",
        "BD" => "bn",
        _ => session().0,
    }
}

fn normalize_country(country: Option<&str>) -> Option<String> {
    country
        .map(str::trim)
        .filter(|country| !country.is_empty())
        .map(str::to_ascii_uppercase)
}

pub fn configured(country: Option<&str>) -> Identity {
    let country = normalize_country(country);
    Identity {
        locale: locale(country.as_deref().unwrap_or("")).to_owned(),
        timezone: session().1.to_owned(),
        country,
    }
}

fn apply_geolocation(identity: &mut Identity, response: &Value) {
    if response.get("status").and_then(Value::as_str) != Some("success") {
        return;
    }
    if let Some(timezone) = response
        .get("timeZone")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        identity.timezone = timezone.to_owned();
    }
    if identity.country.is_none() {
        identity.country = normalize_country(response.get("countryCode").and_then(Value::as_str));
        if let Some(country) = &identity.country {
            identity.locale = locale(country).to_owned();
        }
    }
}

pub async fn resolve(proxy: Option<&Value>, country: Option<&str>) -> Identity {
    let mut identity = configured(country);
    let mut builder = Client::builder().timeout(Duration::from_secs(8));
    match proxy {
        Some(Value::String(url)) if !url.is_empty() => {
            let Ok(proxy) = Proxy::all(url) else {
                return identity;
            };
            builder = builder.proxy(proxy);
        }
        Some(Value::Object(map)) if !map.is_empty() => {
            for (scheme, value) in map {
                let Some(url) = value.as_str() else {
                    return identity;
                };
                let proxy = match scheme.as_str() {
                    "http" => Proxy::http(url),
                    "https" => Proxy::https(url),
                    _ => return identity,
                };
                let Ok(proxy) = proxy else { return identity };
                builder = builder.proxy(proxy);
            }
        }
        _ => return identity,
    }
    let Ok(client) = builder.build() else {
        return identity;
    };
    let Ok(response) = client
        .get("http://ip-api.com/json/?fields=status,countryCode,timeZone")
        .send()
        .await
    else {
        return identity;
    };
    if !response.status().is_success() {
        return identity;
    }
    if let Ok(response) = response.json::<Value>().await {
        apply_geolocation(&mut identity, &response);
    }
    identity
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn brazil_uses_brazilian_portuguese() {
        let identity = configured(Some("BR"));
        assert_eq!(identity.locale, "pt-BR");
        assert_eq!(identity.country.as_deref(), Some("BR"));
    }

    #[test]
    fn country_codes_are_trimmed_and_case_insensitive() {
        let identity = configured(Some(" jp "));
        assert_eq!(identity.locale, "ja");
        assert_eq!(identity.country.as_deref(), Some("JP"));
        assert_eq!(locale("br"), "pt-BR");
        assert_eq!(locale(" gb "), "en-GB");
    }

    #[test]
    fn all_python_country_mappings_are_supported() {
        for (country, expected) in [
            ("US", "en-US"),
            ("GB", "en-GB"),
            ("CA", "en-CA"),
            ("AU", "en-AU"),
            ("NZ", "en-NZ"),
            ("IE", "en-IE"),
            ("IN", "en-IN"),
            ("SG", "en-SG"),
            ("PH", "en-PH"),
            ("MY", "en-MY"),
            ("DE", "de"),
            ("FR", "fr"),
            ("ES", "es-ES"),
            ("IT", "it"),
            ("NL", "nl"),
            ("PL", "pl"),
            ("PT", "pt-PT"),
            ("BR", "pt-BR"),
            ("MX", "es-MX"),
            ("AR", "es-AR"),
            ("CL", "es-CL"),
            ("JP", "ja"),
            ("KR", "ko"),
            ("TW", "zh-TW"),
            ("HK", "zh-HK"),
            ("CN", "zh-CN"),
            ("TR", "tr"),
            ("RU", "ru"),
            ("UA", "uk"),
            ("ID", "id"),
            ("TH", "th"),
            ("VN", "vi"),
            ("SE", "sv-SE"),
            ("NO", "nb-NO"),
            ("DK", "da"),
            ("FI", "fi"),
            ("CZ", "cs"),
            ("HU", "hu"),
            ("RO", "ro"),
            ("GR", "el"),
            ("IL", "he"),
            ("SA", "ar"),
            ("AE", "ar"),
            ("ZA", "en-ZA"),
            ("NG", "en-NG"),
            ("EG", "ar"),
            ("PK", "en-PK"),
            ("BD", "bn"),
        ] {
            assert_eq!(locale(country), expected, "{country}");
        }
    }

    #[test]
    fn configured_country_overrides_detection_but_keeps_proxy_timezone() {
        let mut identity = configured(Some("br"));
        apply_geolocation(
            &mut identity,
            &json!({
                "status": "success", "countryCode": "JP", "timeZone": "Asia/Tokyo"
            }),
        );
        assert_eq!(identity.locale, "pt-BR");
        assert_eq!(identity.country.as_deref(), Some("BR"));
        assert_eq!(identity.timezone, "Asia/Tokyo");
    }

    #[test]
    fn detected_country_supplies_locale_when_country_is_unconfigured() {
        let mut identity = configured(Some(" "));
        apply_geolocation(
            &mut identity,
            &json!({
                "status": "success", "countryCode": "jp", "timeZone": "Asia/Tokyo"
            }),
        );
        assert_eq!(identity.locale, "ja");
        assert_eq!(identity.country.as_deref(), Some("JP"));
        assert_eq!(identity.timezone, "Asia/Tokyo");
    }

    #[test]
    fn failed_or_malformed_geolocation_preserves_session_fallback() {
        let fallback = configured(None);
        for response in [
            Value::Null,
            json!({}),
            json!({"status": "fail", "countryCode": "JP", "timeZone": "Asia/Tokyo"}),
            json!({"status": "success", "countryCode": "", "timeZone": ""}),
            json!({"status": "success", "countryCode": 42, "timeZone": false}),
        ] {
            let mut identity = configured(None);
            apply_geolocation(&mut identity, &response);
            assert_eq!(identity.locale, fallback.locale);
            assert_eq!(identity.timezone, fallback.timezone);
            assert_eq!(identity.country, None);
        }
        assert_eq!(configured(Some("")).locale, fallback.locale);
        assert_eq!(locale("ZZ"), fallback.locale);
        assert_eq!(configured(Some("ZZ")).country.as_deref(), Some("ZZ"));
        assert!(["en-US", "en-GB", "en-CA", "en-AU"].contains(&fallback.locale.as_str()));
        assert!(
            [
                "America/New_York",
                "America/Chicago",
                "America/Denver",
                "America/Los_Angeles",
                "America/Toronto",
                "Europe/London",
                "Europe/Paris",
                "Europe/Berlin"
            ]
            .contains(&fallback.timezone.as_str())
        );
    }

    #[test]
    fn absent_detected_country_can_still_supply_timezone() {
        let mut identity = configured(None);
        let fallback_locale = identity.locale.clone();
        apply_geolocation(
            &mut identity,
            &json!({"status": "success", "timeZone": "Europe/Paris"}),
        );
        assert_eq!(identity.locale, fallback_locale);
        assert_eq!(identity.country, None);
        assert_eq!(identity.timezone, "Europe/Paris");
    }
}
