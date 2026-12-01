use std::time::Duration;

use reqwest::{Client, Url};
use serde_json::{json, Map, Value};

use crate::solvers::Solver;

/// Adapter for North-web-dev/cf-solver.
///
/// cf-solver exposes POST /solve rather than the FlareSolverr /v1 API. This
/// adapter maps FlareSolverr request.get/request.post payloads to that API and
/// converts the returned HTML, cookies and user-agent into a FlareSolverr
/// response. The upstream service does not implement FlareSolverr sessions.
pub struct CfSolver {
    name: String,
    base_url: Url,
    api_key: Option<String>,
    default_proxy: Option<String>,
}

impl CfSolver {
    pub fn new(
        name: String,
        base_url: Url,
        api_key: Option<String>,
        default_proxy: Option<String>,
    ) -> Self {
        Self {
            name,
            base_url,
            api_key,
            default_proxy,
        }
    }

    fn proxy_from_payload(&self, payload: &Value) -> Option<String> {
        let proxy = payload.get("proxy")?;

        if let Some(proxy_url) = proxy.as_str() {
            return Some(proxy_url.to_string());
        }

        let proxy_object = proxy.as_object()?;
        let proxy_url = proxy_object.get("url")?.as_str()?;
        let mut parsed = Url::parse(proxy_url).ok()?;

        if let Some(username) = proxy_object.get("username").and_then(Value::as_str) {
            let _ = parsed.set_username(username);
        }
        if let Some(password) = proxy_object.get("password").and_then(Value::as_str) {
            let _ = parsed.set_password(Some(password));
        }

        Some(parsed.to_string())
    }

    fn cookie_values(cookie_data: &Value, host: &str) -> Vec<Value> {
        cookie_data
            .get("cookies")
            .and_then(Value::as_object)
            .map(|cookies| {
                cookies
                    .iter()
                    .filter_map(|(name, value)| {
                        value.as_str().map(|value| {
                            json!({
                                "name": name,
                                "value": value,
                                "domain": host,
                                "path": "/",
                                "secure": true,
                                "httpOnly": false
                            })
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[async_trait::async_trait]
impl Solver for CfSolver {
    fn name(&self) -> &str { &self.name }

    async fn request(&self, client: Client, payload: Value, timeout: u64) -> Result<Value, ()> {
        let command = payload.get("cmd").and_then(Value::as_str).unwrap_or("");
        let method = match command {
            "request.get" => "GET",
            "request.post" => "POST",
            _ => {
                warning!("[{}] Only request.get and request.post are supported (received {}).", self.name, command);
                return Err(());
            }
        };

        let target_url = payload.get("url").and_then(Value::as_str).ok_or_else(|| {
            warning!("[{}] Request payload is missing url.", self.name);
        })?;

        let endpoint = self.base_url.join("solve").map_err(|error| {
            warning!("[{}] Invalid solve endpoint URL: {}", self.name, error);
        })?;

        let mut body = Map::new();
        body.insert("url".to_string(), Value::String(target_url.to_string()));
        body.insert("method".to_string(), Value::String(method.to_string()));

        if let Some(headers) = payload.get("headers").filter(|value| value.is_object()) {
            body.insert("headers".to_string(), headers.clone());
        }

        let proxy = self.proxy_from_payload(&payload).or_else(|| self.default_proxy.clone());
        if let Some(proxy) = proxy {
            body.insert("proxy".to_string(), Value::String(proxy));
        }

        if method == "POST" {
            let post_data = payload
                .get("postData")
                .or_else(|| payload.get("data"))
                .cloned()
                .unwrap_or(Value::Null);
            body.insert("data".to_string(), post_data);
        }

        let mut request = client
            .post(endpoint)
            .json(&Value::Object(body))
            .timeout(Duration::from_millis(timeout));

        if let Some(api_key) = &self.api_key {
            request = request.header("X-API-Key", api_key);
        }

        info!("[{}] Trying: {} ({})...", self.name, target_url, method);

        let response = request.send().await.map_err(|error| {
            warning!("[{}] Solve request failed: {}", self.name, error);
        })?;

        if !response.status().is_success() {
            warning!("[{}] Solver API returned HTTP {}.", self.name, response.status());
            return Err(());
        }

        let result: Value = response.json().await.map_err(|error| {
            warning!("[{}] Invalid solver API response: {}", self.name, error);
        })?;

        if result.get("ok").and_then(Value::as_bool) == Some(false) {
            warning!(
                "[{}] Could not solve challenge (solved_by: {}).",
                self.name,
                result.get("solved_by").and_then(Value::as_str).unwrap_or("unknown")
            );
            return Err(());
        }

        let final_url = result
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or(target_url);
        let status_code = result
            .get("status")
            .and_then(Value::as_u64)
            .unwrap_or(200);
        let html = result.get("body").and_then(Value::as_str).unwrap_or("");
        let user_agent = result.get("user_agent").and_then(Value::as_str).unwrap_or("");
        let host = Url::parse(target_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_default();
        let cookies = Self::cookie_values(&result, &host);

        let mut headers = Map::new();
        headers.insert(
            "content-type".to_string(),
            Value::String("text/html; charset=utf-8".to_string()),
        );

        info!(
            "[{}] succeeded using {} (HTTP {}).",
            self.name,
            result.get("solved_by").and_then(Value::as_str).unwrap_or("unknown"),
            status_code
        );

        Ok(json!({
            "status": "ok",
            "message": "Challenge solved",
            "solution": {
                "url": final_url,
                "status": status_code,
                "headers": headers,
                "response": html,
                "cookies": cookies,
                "userAgent": user_agent
            }
        }))
    }

    async fn session(&self, _client: Client, _payload: Value) -> Result<Value, ()> {
        warning!("[{}] Session commands are not supported by cf-solver.", self.name);
        Err(())
    }
}
