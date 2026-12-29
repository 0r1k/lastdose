//! Resolves IANA time zone names: detected online from the public IP address,
//! configured on the local machine, or entered by hand.

use std::time::{Duration, Instant};
use std::{env, fs};

use jiff::tz::TimeZone;
use serde_json::Value;

/// Stands for "whatever the machine uses" when the IANA name is unknown.
pub const LOCAL_NAME: &str = "Local";

/// Zones offered if the system has no zone list (e.g. Windows).
const COMMON: [&str; 14] = [
    "UTC",
    "Europe/Moscow",
    "Europe/Kyiv",
    "Europe/Minsk",
    "Europe/Bucharest",
    "Europe/Berlin",
    "Europe/London",
    "Asia/Almaty",
    "Asia/Tbilisi",
    "Asia/Yekaterinburg",
    "Asia/Novosibirsk",
    "Asia/Vladivostok",
    "America/New_York",
    "America/Los_Angeles",
];

/// Resolves a stored name; empty and [`LOCAL_NAME`] map to the system zone.
pub fn load(name: &str) -> Option<TimeZone> {
    if name.is_empty() || name == LOCAL_NAME {
        return Some(TimeZone::system());
    }
    TimeZone::get(name).ok()
}

fn known(name: &str) -> bool {
    !name.is_empty() && name != LOCAL_NAME && load(name).is_some()
}

/// The IANA name of the machine's zone, or [`LOCAL_NAME`].
pub fn detect() -> String {
    let from_env = env::var("TZ").ok().map(|v| v.trim_start_matches(':').to_string());
    let from_link = || {
        let path = fs::canonicalize("/etc/localtime").ok()?;
        let name = path.to_str()?.split_once("zoneinfo/")?.1;
        Some(name.trim_start_matches("posix/").to_string())
    };
    let from_file = || Some(fs::read_to_string("/etc/timezone").ok()?.trim().to_string());
    from_env
        .filter(|n| known(n))
        .or_else(|| from_link().filter(|n| known(n)))
        .or_else(|| from_file().filter(|n| known(n)))
        .or_else(|| TimeZone::system().iana_name().map(str::to_string))
        .unwrap_or_else(|| LOCAL_NAME.to_string())
}

/// A geolocation service that reports the caller's IANA zone, guessed from the
/// public IP. Free tiers rate-limit, hence several of them.
struct Provider {
    url: &'static str,
    /// Path to the zone in a JSON answer; empty for plain text.
    path: &'static [&'static str],
}

const PROVIDERS: [Provider; 5] = [
    Provider { url: "https://ipinfo.io/timezone", path: &[] },
    Provider { url: "https://ipwho.is/?fields=timezone", path: &["timezone", "id"] },
    Provider { url: "https://api.ipapi.is/", path: &["timezone"] },
    Provider { url: "https://get.geojs.io/v1/ip/geo.json", path: &["timezone"] },
    Provider { url: "https://ipapi.co/timezone", path: &[] },
];

impl Provider {
    fn parse(&self, body: &str) -> Option<String> {
        if self.path.is_empty() {
            return Some(body.trim().to_string());
        }
        let v: Value = serde_json::from_str(body).ok()?;
        self.path.iter().try_fold(&v, |v, k| v.get(k))?.as_str().map(str::to_string)
    }

    fn fetch(&self, timeout: Duration) -> Option<String> {
        let config = ureq::Agent::config_builder().timeout_global(Some(timeout)).build();
        let mut resp = config.new_agent().get(self.url).call().ok()?;
        let body = resp.body_mut().with_config().limit(4096).read_to_string().ok()?;
        self.parse(&body).filter(|n| known(n))
    }
}

/// Detects the zone from the public IP address via geolocation services.
pub fn online() -> Option<String> {
    let start = Instant::now();
    PROVIDERS.iter().find_map(|p| {
        let left = Duration::from_secs(10).checked_sub(start.elapsed())?;
        p.fetch(left.min(Duration::from_secs(4)))
    })
}

/// Every known zone name, sorted, after UTC.
pub fn all() -> Vec<String> {
    // tzdata.zi: "Z Europe/Berlin ..." lines define zones.
    let from_zi = |l: &str| l.strip_prefix("Z ")?.split_whitespace().next().map(str::to_string);
    // zone1970.tab: "DE<TAB>+5230+01322<TAB>Europe/Berlin".
    let from_tab = |l: &str| (!l.starts_with('#')).then(|| l.split('\t').nth(2).map(str::to_string))?;
    type Parse<'a> = &'a dyn Fn(&str) -> Option<String>;
    let lists: [(&str, Parse); 2] = [
        ("/usr/share/zoneinfo/tzdata.zi", &from_zi),
        ("/usr/share/zoneinfo/zone1970.tab", &from_tab),
    ];
    for (path, parse) in lists {
        let Ok(text) = fs::read_to_string(path) else { continue };
        let mut names: Vec<String> = text
            .lines()
            .filter_map(parse)
            .filter(|n| n.contains('/') && !n.starts_with("Etc/"))
            .collect();
        names.sort();
        names.dedup();
        if !names.is_empty() {
            names.insert(0, "UTC".into());
            return names;
        }
    }
    COMMON.map(str::to_string).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_zones_load() {
        let zones = all();
        assert!(zones.len() >= COMMON.len());
        for z in zones.iter().map(String::as_str).chain(COMMON) {
            assert!(known(z), "{z}");
        }
        assert!(!known("Mars/Olympus") && !known(""));
        assert!(known(&detect()) || detect() == LOCAL_NAME);
    }

    #[test]
    fn provider_parsers() {
        let bodies = [
            "Europe/Bucharest\n",
            r#"{"timezone":{"id":"Europe/Bucharest","utc":"+03:00"}}"#,
            r#"{"ip":"1.2.3.4","timezone":"Europe/Bucharest"}"#,
            r#"{"timezone":"Europe\/Bucharest"}"#,
            "Europe/Bucharest",
        ];
        for (p, body) in PROVIDERS.iter().zip(bodies) {
            assert_eq!(p.parse(body).as_deref(), Some("Europe/Bucharest"), "{}", p.url);
            // Rate-limit pages must not be mistaken for a zone.
            let limited = p.parse(r#"{"status":429,"error":"Rate limit hit"}"#);
            assert!(!limited.is_some_and(|n| known(&n)), "{}", p.url);
        }
    }
}
