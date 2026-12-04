//! "Check for updates" in Settings. It runs only when the user clicks the button: one GET to
//! GitHub's latest-release API, carrying nothing about the user, the vault or usage.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const LATEST: &str = "https://api.github.com/repos/2nieGarcia/narai/releases/latest";
/// Every release uploads its installer under this same name, so the link never changes.
pub const DOWNLOAD: &str =
    "https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Windows-Setup.exe";

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Update {
    Current,
    Available {
        version: String,
    },
    /// No network, a timeout, a 404 (the repo is private) or an answer that isn't a release.
    Failed,
}

/// `1.2.3`, with an optional leading `v` and a `-beta`/`+build` suffix ignored.
fn parse(version: &str) -> Option<[u64; 3]> {
    let core = version.strip_prefix('v').unwrap_or(version);
    let core = core.split(['-', '+']).next()?;
    let parts: Vec<u64> = core
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Is `latest` a newer version than `installed`? Compared as numbers, so 0.10.0 > 0.9.0.
pub fn newer(installed: &str, latest: &str) -> Option<bool> {
    Some(parse(latest)? > parse(installed)?)
}

/// What the API's answer (`None` when the request failed) means for this install.
pub fn outcome(installed: &str, body: Option<&str>) -> Update {
    let tag = body
        .and_then(|b| serde_json::from_str::<Value>(b).ok())
        .and_then(|reply| reply["tag_name"].as_str().map(str::to_string));
    let Some(tag) = tag else {
        return Update::Failed;
    };
    match newer(installed, &tag) {
        Some(true) => Update::Available {
            version: tag.strip_prefix('v').unwrap_or(&tag).to_string(),
        },
        Some(false) => Update::Current,
        None => Update::Failed,
    }
}

/// Ask GitHub for the latest release. Blocking, so callers run it off the main thread.
pub fn check(installed: &str) -> Update {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent(format!("Narai/{installed}"))
        .build();
    let body = ureq::Agent::new_with_config(config)
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()
        .and_then(|mut reply| reply.body_mut().read_to_string().ok());
    outcome(installed, body.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str) -> String {
        json!({ "tag_name": tag, "name": "Narai", "draft": false, "prerelease": false }).to_string()
    }

    #[test]
    fn versions_compare_as_numbers_not_strings() {
        assert_eq!(newer("0.9.0", "0.10.0"), Some(true));
        assert_eq!(newer("0.10.0", "0.9.0"), Some(false));
        assert_eq!(newer("0.2.0", "v0.2.0"), Some(false));
        assert_eq!(newer("0.2.0", "v0.2.1"), Some(true));
        assert_eq!(newer("0.2.9", "1.0.0"), Some(true));
        assert_eq!(newer("1.0.0", "0.99.99"), Some(false));
        assert_eq!(newer("0.3.0", "0.3.0-beta"), Some(false));
        assert_eq!(newer("0.2.0", "latest"), None);
        assert_eq!(newer("0.2.0", "0.3"), None);
        assert_eq!(newer("0.2.0", "0.3.0.1"), None);
    }

    #[test]
    fn a_release_answer_says_up_to_date_or_names_the_newer_version() {
        assert_eq!(outcome("0.2.0", Some(&release("v0.2.0"))), Update::Current);
        assert_eq!(outcome("0.3.0", Some(&release("v0.2.0"))), Update::Current);
        assert_eq!(
            outcome("0.9.0", Some(&release("v0.10.0"))),
            Update::Available {
                version: "0.10.0".into()
            }
        );
    }

    #[test]
    fn no_answer_or_an_unreadable_one_means_couldnt_check() {
        assert_eq!(outcome("0.2.0", None), Update::Failed);
        assert_eq!(outcome("0.2.0", Some("not json")), Update::Failed);
        // What GitHub answers while the repo is private (sent with a 404).
        let not_found = json!({ "message": "Not Found", "status": "404" }).to_string();
        assert_eq!(outcome("0.2.0", Some(&not_found)), Update::Failed);
        assert_eq!(outcome("0.2.0", Some(&release("nightly"))), Update::Failed);
    }

    #[test]
    fn the_screen_gets_a_status_it_can_switch_on() {
        let json = |u: Update| serde_json::to_value(u).unwrap();
        assert_eq!(json(Update::Current), json!({ "status": "current" }));
        assert_eq!(
            json(Update::Available {
                version: "0.3.0".into()
            }),
            json!({ "status": "available", "version": "0.3.0" })
        );
        assert_eq!(json(Update::Failed), json!({ "status": "failed" }));
    }
}
