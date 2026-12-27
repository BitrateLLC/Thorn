//! The newest Rose release, from where the project's "latest release" page redirects to
//! (the GitHub API would limit the panel to 60 requests an hour).

use crate::shared::http_client;
use crate::shared::live::{Live, Topic};
use chrono::Utc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const LATEST_URL: &str = "https://github.com/BitrateLLC/Rose/releases/latest";

/// How long an answer is good for.
const FRESH: Duration = Duration::from_secs(600);
/// How soon a failed check is tried again, and how often anyone may force one.
const RETRY: Duration = Duration::from_secs(15);

/// A release version: `v1.2.3` or `v1.2.3-rc.1`, the `v` optional.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    number: [u64; 3],
    pre_release: bool,
}

impl Version {
    fn parse(tag: &str) -> Option<Self> {
        let tag = tag.strip_prefix('v').unwrap_or(tag);
        let (number, pre) = match tag.split_once('-') {
            Some((number, pre)) => (number, Some(pre)),
            None => (tag, None),
        };
        if pre.is_some_and(|p| {
            p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        }) {
            return None;
        }
        let parts: Vec<u64> = number
            .split('.')
            .map(|p| {
                let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
                digits.then(|| p.parse().ok()).flatten()
            })
            .collect::<Option<_>>()?;
        Some(Self {
            number: parts.try_into().ok()?,
            pre_release: pre.is_some(),
        })
    }
}

/// Whether `latest` is newer than `installed`. Development builds have no version to
/// compare and are left alone.
pub fn is_outdated(installed: &str, latest: &str) -> bool {
    match (Version::parse(installed), Version::parse(latest)) {
        (Some(a), Some(b)) => {
            a.number < b.number || (a.number == b.number && a.pre_release && !b.pre_release)
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub latest: Option<String>,
    pub at: Option<i64>,
    pub error: Option<String>,
    tried: Option<Instant>,
}

impl Checked {
    fn is_due(&self) -> bool {
        let good_for = if self.error.is_some() { RETRY } else { FRESH };
        self.tried.is_none_or(|t| t.elapsed() >= good_for)
    }
}

#[derive(Clone)]
pub struct Releases {
    url: String,
    client: reqwest::Client,
    checked: Arc<Mutex<Checked>>,
    /// Held during a check, so there is only one at a time.
    checking: Arc<tokio::sync::Mutex<()>>,
}

impl Releases {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            client: http_client::outbound(),
            checked: Arc::default(),
            checking: Arc::default(),
        }
    }

    /// What is known now. An old answer is refreshed in the background.
    pub fn current(&self, live: &Live) -> Checked {
        let known = self.known();
        if known.is_due()
            && let Ok(guard) = self.checking.clone().try_lock_owned()
        {
            let releases = self.clone();
            let live = live.clone();
            tokio::spawn(async move {
                releases.fetch().await;
                drop(guard);
                live.changed(Topic::Upgrades);
            });
        }
        known
    }

    /// Checks now, unless that was done a moment ago.
    pub async fn refresh(&self) -> Checked {
        let _guard = self.checking.lock().await;
        if self.known().tried.is_none_or(|t| t.elapsed() >= RETRY) {
            self.fetch().await;
        }
        self.known()
    }

    fn known(&self) -> Checked {
        self.checked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    async fn fetch(&self) {
        let result = self.latest_tag().await;
        let mut checked = self.checked.lock().unwrap_or_else(|e| e.into_inner());
        checked.tried = Some(Instant::now());
        match result {
            Ok(tag) => {
                checked.latest = Some(tag);
                checked.at = Some(Utc::now().timestamp());
                checked.error = None;
            }
            Err(error) => {
                tracing::warn!(error = %error, "could not look up the latest Rose release");
                checked.error = Some(error);
            }
        }
    }

    async fn latest_tag(&self) -> Result<String, String> {
        let reply = self
            .client
            .head(&self.url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?;
        reply
            .url()
            .path()
            .split_once("/releases/tag/")
            .map(|(_, tag)| tag.to_string())
            .filter(|tag| Version::parse(tag).is_some())
            .ok_or_else(|| "no release found".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_release_makes_a_machine_outdated() {
        for (installed, latest, outdated) in [
            ("0.1.9", "v0.1.10", true),
            ("0.1.10", "v0.1.10", false),
            ("0.2.0", "v0.1.10", false),
            ("0.2.0-rc.1", "v0.2.0", true),
            ("dev-abc1234", "v0.2.0", false),
            ("0.1.9", "v0.2", false),
            ("0.1.9", "v0.2.0/..", false),
        ] {
            assert_eq!(
                is_outdated(installed, latest),
                outdated,
                "{installed} -> {latest}"
            );
        }
    }
}
