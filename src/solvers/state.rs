use std::{sync::Arc, time::Duration};

use reqwest::Client;
use serde_json::Value;
use tokio::task::JoinSet;

use super::{CfSolver, CloudflareBypassSolver, FlareSolverrSolver, Solver};
use crate::env;

/////////////////////////////////////////////////////
// State
/////////////////////////////////////////////////////
pub struct SolversState {
    pub client: Client,
    pub solvers: Vec<Arc<dyn Solver>>,
}

impl SolversState {
    pub fn new(environment: &env::EnvOptions) -> Self {
        let client = Client::builder()
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to build HTTP client");

        let mut solvers: Vec<Arc<dyn Solver>> = Vec::new();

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
        if let Some(url) = &environment.momentarr_url {
            solvers.push(Arc::new(FlareSolverrSolver::new("momentarr".to_string(), url.to_string())));
        }
        if let Some(url) = &environment.cloudflare_bypass_url {
            solvers.push(Arc::new(CloudflareBypassSolver::new("cloudflare-bypass".to_string(), url.clone())));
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

        info!("[proxy] Registered {} solver backend(s).", solvers.len());

        Self { client, solvers }
    }

    pub async fn request_cmd(&self, payload: Value, timeout: u64) -> Result<Value, ()> {
        if self.solvers.is_empty() {
            error!("[proxy] No enabled solvers.");
            return Err(());
        }

        let mut set: JoinSet<Result<Value, ()>> = JoinSet::new();

        for solver in &self.solvers {
            let solver = Arc::clone(solver);
            let client = self.client.clone();
            let payload = payload.clone();
            set.spawn(async move { solver.request(client, payload, timeout).await });
        }

        while let Some(res) = set.join_next().await {
            match res {
                Ok(Ok(value)) => {
                    set.abort_all();
                    return Ok(value);
                }
                Ok(Err(_)) => {}
                Err(error) if error.is_cancelled() => return Err(()),
                Err(error) => {
                    warning!("[proxy] Task error: {}", error);
                    return Err(());
                }
            }
        }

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
