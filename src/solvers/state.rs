use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use reqwest::Client;
use serde_json::Value;

use super::{
    CfSolver, CloudflareBypassSolver, FlareSolverrSolver, Solver, validate_response,
};
use crate::env;

#[derive(Clone, Copy, Default)]
struct SolverStats {
    successes: u64,
    failures: u64,
}

impl SolverStats {
    // Beta-prior smoothing prevents a single early result from dominating.
    fn score(self) -> f64 {
        (self.successes + 1) as f64 / (self.successes + self.failures + 2) as f64
    }
}

/////////////////////////////////////////////////////
// State
/////////////////////////////////////////////////////
pub struct SolversState {
    pub client: Client,
    pub solvers: Vec<Arc<dyn Solver>>,
    // In-memory per-domain history. It is intentionally ephemeral: no target
    // URLs, cookies, HTML or request bodies are persisted.
    stats: Mutex<HashMap<String, HashMap<String, SolverStats>>>,
}

impl SolversState {
    pub fn new(environment: &env::EnvOptions) -> Self {
        let client = Client::builder()
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to build HTTP client");

        let mut solvers: Vec<Arc<dyn Solver>> = Vec::new();

        // Momentarr is deliberately first when configured so requests pass
        // through its cache/serialization layer before standalone backends.
        if let Some(url) = &environment.momentarr_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("momentarr".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.flaresolverr_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("flaresolverr".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.byparr_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("byparr".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.trawl_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("trawl".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.solverr_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("solverr".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.flaresolverr_go_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("flaresolverr-go".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.cf_solver_url {
            solvers.push(Arc::new(CfSolver::new(
                "cf-solver".to_string(),
                url.clone(),
                environment.cf_solver_api_key.clone(),
                environment.cf_solver_proxy.clone(),
            )));
        }
        if let Some(url) = &environment.cloudflare_bypass_url {
            solvers.push(Arc::new(CloudflareBypassSolver::new("cloudflare-bypass".to_string(), url.clone())));
        }

        info!("[proxy] Registered {} solver backend(s).", solvers.len());

        Self {
            client,
            solvers,
            stats: Mutex::new(HashMap::new()),
        }
    }

    fn domain_from_payload(payload: &Value) -> String {
        payload
            .get("url")
            .and_then(Value::as_str)
            .and_then(|url| reqwest::Url::parse(url).ok())
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn record_result(&self, domain: &str, solver: &str, success: bool) {
        if let Ok(mut stats) = self.stats.lock() {
            // Keep the adaptive cache bounded for crawlers visiting many hosts.
            if !stats.contains_key(domain) && stats.len() >= 2048 {
                stats.clear();
            }

            let entry = stats
                .entry(domain.to_string())
                .or_default()
                .entry(solver.to_string())
                .or_default();

            if success {
                entry.successes = entry.successes.saturating_add(1);
            } else {
                entry.failures = entry.failures.saturating_add(1);
            }
        }
    }

    pub async fn request_cmd(&self, payload: Value, timeout: u64) -> Result<Value, ()> {
        if self.solvers.is_empty() {
            error!("[proxy] No enabled solvers.");
            return Err(());
        }

        let domain = Self::domain_from_payload(&payload);
        let domain_stats = self
            .stats
            .lock()
            .map(|stats| stats.get(&domain).cloned().unwrap_or_default())
            .unwrap_or_default();

        // Keep configured order for ties, but prefer solvers that have
        // actually returned valid pages for this domain in previous requests.
        let mut ordered_solvers = self.solvers.clone();
        ordered_solvers.sort_by(|a, b| {
            let score_a = domain_stats.get(a.name()).copied().unwrap_or_default().score();
            let score_b = domain_stats.get(b.name()).copied().unwrap_or_default().score();
            score_b.total_cmp(&score_a)
        });

        let mut last_failure = "all configured solvers failed".to_string();
        let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout.max(1));

        for solver in ordered_solvers {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                last_failure = "request maxTimeout budget exhausted".to_string();
                warning!("[proxy] No time remains to try backend '{}'.", solver.name());
                break;
            }
            let remaining_ms = remaining.as_millis().min(u64::MAX as u128).max(1) as u64;

            info!(
                "[proxy] Trying backend '{}' for domain '{}' ({} ms remain).",
                solver.name(),
                domain,
                remaining_ms
            );

            match tokio::time::timeout_at(
                deadline,
                solver.request(self.client.clone(), payload.clone(), remaining_ms),
            )
            .await
            {
                Ok(Ok(value)) => match validate_response(&value) {
                    Ok(()) => {
                        self.record_result(&domain, solver.name(), true);
                        info!(
                            "[proxy] Backend '{}' returned a valid page for '{}'.",
                            solver.name(),
                            domain
                        );
                        return Ok(value);
                    }
                    Err(reason) => {
                        warning!(
                            "[proxy] Backend '{}' returned an invalid/challenged page for '{}': {}. Falling back.",
                            solver.name(),
                            domain,
                            reason
                        );
                        last_failure = format!("{}: {}", solver.name(), reason);
                        self.record_result(&domain, solver.name(), false);
                    }
                },
                Ok(Err(())) => {
                    warning!(
                        "[proxy] Backend '{}' failed for '{}'. Falling back.",
                        solver.name(),
                        domain
                    );
                    last_failure = format!("{}: request failed", solver.name());
                    self.record_result(&domain, solver.name(), false);
                }
                Err(_) => {
                    warning!(
                        "[proxy] Backend '{}' timed out for '{}'; maxTimeout budget exhausted.",
                        solver.name(),
                        domain
                    );
                    last_failure = format!("{}: timeout", solver.name());
                    self.record_result(&domain, solver.name(), false);
                    break;
                }
            }
        }

        error!(
            "[proxy] No backend returned a valid page for '{}'. Last failure: {}",
            domain,
            last_failure
        );
        Err(())
    }

    pub async fn session_cmd(&self, payload: Value) -> Result<Value, ()> {
        if self.solvers.is_empty() {
            error!("[proxy] No enabled solvers.");
            return Err(());
        }

        self.solvers.first().unwrap().session(self.client.clone(), payload).await
    }
}
