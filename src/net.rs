use std::time::Duration;

use serde_json::Value;
use ureq::{Agent, Error};

use crate::catalog::AppId;

pub const USER_AGENT: &str = concat!("opencodeLauncher/", env!("CARGO_PKG_VERSION"));

pub fn agent() -> Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(Duration::from_secs(45))
        .timeout_write(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .build()
}

/// Unauthenticated GitHub API URL for the latest release of one app.
pub fn latest_release_url(app: AppId) -> String {
    format!(
        "https://api.github.com/repos/opencodepers/{}/releases/latest",
        app.repo()
    )
}

/// Fetch the raw latest-release JSON. Never uses a token.
pub fn fetch_latest_release(app: AppId) -> Result<Value, String> {
    let agent = agent();
    let response = agent
        .get(&latest_release_url(app))
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|err| friendly_request_error(&err))?;
    let body = response
        .into_string()
        .map_err(|_| "GitHub sent an answer that could not be read.".to_string())?;
    serde_json::from_str(&body)
        .map_err(|_| "GitHub returned an answer that is not valid JSON.".to_string())
}

/// Fetch a small text file (checksum list or `.sha256`).
pub fn fetch_text(agent: &Agent, url: &str) -> Result<String, String> {
    let response = agent
        .get(url)
        .set("Accept", "application/octet-stream")
        .call()
        .map_err(|err| friendly_request_error(&err))?;
    response
        .into_string()
        .map_err(|_| "The checksum file could not be read.".to_string())
}

/// Short, clear messages for network failures shown in the launcher.
pub fn friendly_request_error(err: &Error) -> String {
    match err {
        Error::Status(code, _) if *code == 403 || *code == 429 => {
            format!("GitHub rate limit reached (HTTP {code}). Try again later.")
        }
        Error::Status(code, _) => format!("GitHub returned HTTP {code}."),
        Error::Transport(_) => {
            "Could not reach GitHub. Check your internet connection.".to_string()
        }
    }
}
