use serde_json::Value;

/// Result of checking whether a FlareSolverr-shaped response contains the
/// requested page rather than an unresolved anti-bot challenge.
pub fn validate_response(data: &Value) -> Result<(), String> {
    if data.get("status").and_then(Value::as_str) != Some("ok") {
        let message = data
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("backend did not return status=ok");
        return Err(format!("backend status is not ok: {message}"));
    }

    let solution = data
        .get("solution")
        .and_then(Value::as_object)
        .ok_or_else(|| "response is missing solution object".to_string())?;

    let status = solution
        .get("status")
        .and_then(Value::as_u64)
        .ok_or_else(|| "solution is missing a numeric HTTP status".to_string())?;

    // 403/429 are strong signals of a block. 5xx means the target did not
    // return a usable page. 404 is deliberately allowed: it can be a genuine
    // target page and is not, by itself, evidence of a failed bypass.
    if status == 403 || status == 429 {
        return Err(format!("target returned HTTP {status}"));
    }
    if status >= 500 {
        return Err(format!("target returned server error HTTP {status}"));
    }

    if let Some(headers) = solution.get("headers").and_then(Value::as_object) {
        let challenge_header = headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("cf-mitigated")
                && value
                    .as_str()
                    .map(|value| value.eq_ignore_ascii_case("challenge"))
                    .unwrap_or(false)
        });
        if challenge_header {
            return Err("response header cf-mitigated: challenge".to_string());
        }
    }

    let html = solution
        .get("response")
        .and_then(Value::as_str)
        .ok_or_else(|| "solution is missing HTML response".to_string())?;

    if html.trim().is_empty() {
        return Err("solver returned an empty HTML response".to_string());
    }

    if let Some(marker) = challenge_marker(html, status) {
        return Err(format!("response still contains an anti-bot challenge ({marker})"));
    }

    Ok(())
}

/// Only treat combinations/strong phrases as a challenge. A lone occurrence
/// of words such as "captcha" or "cloudflare" is common in normal page content.
fn challenge_marker(html: &str, status: u64) -> Option<&'static str> {
    let lower = html.to_ascii_lowercase();

    let strong_phrases = [
        "just a moment...",
        "checking your browser before accessing",
        "attention required! | cloudflare",
        "you are being rate limited",
        "verify you are human",
        "enable javascript and cookies to continue",
        "sorry, you have been blocked",
        "we have detected unusual activity",
        "please complete the security check",
        "your request has been blocked",
        "automated requests are not allowed",
        "are you a robot",
    ];

    if let Some(marker) = strong_phrases.iter().find(|marker| lower.contains(**marker)) {
        return Some(*marker);
    }

    let cloudflare_challenge = lower.contains("cf-chl-")
        || lower.contains("challenge-platform")
        || lower.contains("__cf_chl");
    if cloudflare_challenge {
        return Some("Cloudflare challenge script");
    }

    let turnstile = lower.contains("cf-turnstile");
    let captcha_context = lower.contains("captcha")
        || lower.contains("challenge")
        || lower.contains("robot");
    if turnstile && captcha_context {
        return Some("Turnstile/CAPTCHA challenge");
    }

    if status == 503
        && (lower.contains("cloudflare") || lower.contains("challenge"))
    {
        return Some("HTTP 503 challenge page");
    }

    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::validate_response;

    fn response(status: u64, html: &str) -> serde_json::Value {
        json!({
            "status": "ok",
            "solution": {
                "status": status,
                "response": html
            }
        })
    }

    #[test]
    fn accepts_normal_html() {
        assert!(validate_response(&response(
            200,
            "<html><title>Shop</title><body>Products</body></html>"
        ))
        .is_ok());
    }

    #[test]
    fn accepts_a_real_not_found_page() {
        assert!(validate_response(&response(404, "<html><body>Not found</body></html>")).is_ok());
    }

    #[test]
    fn rejects_http_block_statuses() {
        assert!(validate_response(&response(403, "<html>Access denied</html>")).is_err());
        assert!(validate_response(&response(429, "<html>Slow down</html>")).is_err());
    }

    #[test]
    fn rejects_cloudflare_challenge_even_when_backend_says_ok() {
        assert!(validate_response(&response(
            200,
            "<html><title>Just a moment...</title><script src='/cdn-cgi/challenge-platform'></script></html>"
        ))
        .is_err());
    }

    #[test]
    fn rejects_cloudflare_challenge_response_header() {
        let value = json!({
            "status": "ok",
            "solution": {
                "status": 200,
                "headers": {"cf-mitigated": "challenge"},
                "response": "<html>content</html>"
            }
        });
        assert!(validate_response(&value).is_err());
    }

    #[test]
    fn rejects_empty_html_and_missing_solution() {
        assert!(validate_response(&response(200, "  ")).is_err());
        assert!(validate_response(&json!({"status":"ok"})).is_err());
    }

    #[test]
    fn does_not_reject_a_page_for_the_word_captcha_alone() {
        assert!(validate_response(&response(
            200,
            "<html><body>Our support page explains how captcha works.</body></html>"
        ))
        .is_ok());
    }

    #[test]
    fn rejects_non_ok_backend_status() {
        assert!(validate_response(&json!({
            "status": "error",
            "message": "navigation failed"
        }))
        .is_err());
    }
}
