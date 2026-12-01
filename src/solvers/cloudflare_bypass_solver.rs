use std::time::Duration;

use reqwest::{Client, Url};
use serde_json::{json, Map, Value};

use crate::solvers::Solver;

/// Adapter for CloudflareBypassForScraping.
///
/// The upstream project exposes /html and /cookies rather than the FlareSolverr
/// /v1 API. This adapter combines those endpoints into a FlareSolverr-shaped
/// request.get response so existing aggregate clients keep using /v1.
pub struct CloudflareBypassSolver {
    name: String,
    base_url: Url,
}

impl CloudflareBypassSolver {
    pub fn new(name: String, base_url: Url) -> Self {
        Self { name, base_url }
    }

    fn endpoint(&self, path: &str, target_url: &str) -> Result<Url, ()> {
        let mut endpoint = self.base_url.join(path).map_err(|error| {
            warning!("[{}] Invalid endpoint URL: {}", self.name, error);
        })?;
        endpoint.query_pairs_mut().append_pair("url", target_url);
        Ok(endpoint)
    }
}

#[async_trait::async_trait]
impl Solver for CloudflareBypassSolver {
    fn name(&self) -> &str {
        &self.name
    }

    async fn request(&self, client: Client, payload: Value, timeout: u64) -> Result<Value, ()> {
        let cmd = payload.get("cmd").and_then(Value::as_str).unwrap_or("");
        if cmd != "request.get" {
            warning!("[{}] Only request.get is supported by this adapter (received {}).", self.name, cmd);
            return Err(());
        }

        let target_url = payload.get("url").and_then(Value::as_str).ok_or_else(|| {
            warning!("[{}] request.get payload is missing url.", self.name);
        })?;

        info!("[{}] Trying: {}...", self.name, target_url);

        let html_endpoint = self.endpoint("html", target_url)?;
        let html_response = client
            .get(html_endpoint)
            .timeout(Duration::from_millis(timeout))
            .send()
            .await
            .map_err(|error| {
                warning!("[{}] HTML request failed: {}", self.name, error);
            })?;

        let upstream_status = html_response.status();
        if !upstream_status.is_success() {
            warning!("[{}] HTML endpoint returned HTTP {}.", self.name, upstream_status);
            return Err(());
        }

        let final_url = html_response
            .headers()
            .get("x-cf-bypasser-final-url")
            .and_then(|value| value.to_str().ok())
            .unwrap_or(target_url)
            .to_string();
        let user_agent = html_response
            .headers()
            .get("x-cf-bypasser-user-agent")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();

        let mut response_headers = Map::new();
        for (name, value) in html_response.headers() {
            if let Ok(value) = value.to_str() {
                response_headers.insert(name.as_str().to_string(), Value::String(value.to_string()));
            }
        }

        let html = html_response.text().await.map_err(|error| {
            warning!("[{}] Could not read HTML response: {}", self.name, error);
        })?;

        // /html exposes the rendered page; /cookies exposes the matching
        // clearance cookie values and user-agent required by downstream clients.
        let cookies_endpoint = self.endpoint("cookies", target_url)?;
        let cookies_response = client
            .get(cookies_endpoint)
            .timeout(Duration::from_millis(timeout))
            .send()
            .await
            .map_err(|error| {
                warning!("[{}] Cookie request failed: {}", self.name, error);
            })?;

        if !cookies_response.status().is_success() {
            warning!("[{}] Cookie endpoint returned HTTP {}.", self.name, cookies_response.status());
            return Err(());
        }

        let cookie_data: Value = cookies_response.json().await.map_err(|error| {
            warning!("[{}] Invalid cookie response: {}", self.name, error);
        })?;
        let cookie_map = cookie_data.get("cookies").and_then(Value::as_object).ok_or_else(|| {
            warning!("[{}] Cookie response does not contain a cookies object.", self.name);
        })?;

        let host = Url::parse(target_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_default();

        let cookies: Vec<Value> = cookie_map
            .iter()
            .map(|(name, value)| {
                json!({
                    "name": name,
                    "value": value.as_str().unwrap_or(""),
                    "domain": host,
                    "path": "/",
                    "secure": true,
                    "httpOnly": false
                })
            })
            .collect();

        let response_user_agent = cookie_data
            .get("user_agent")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or(&user_agent);

        info!("[{}] succeeded", self.name);

        Ok(json!({
            "status": "ok",
            "message": "Challenge solved",
            "solution": {
                "url": final_url,
                "status": upstream_status.as_u16(),
                "headers": response_headers,
                "response": html,
                "cookies": cookies,
                "userAgent": response_user_agent
            }
        }))
    }

    async fn session(&self, _client: Client, _payload: Value) -> Result<Value, ()> {
        warning!("[{}] Session commands are not supported by CloudflareBypassForScraping.", self.name);
        Err(())
    }
}
