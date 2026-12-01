use std::env;

use thiserror::Error;
use url::Url;

use crate::logging::LogLevel;

/////////////////////////////////////////////////////
// EnvError
/////////////////////////////////////////////////////
#[derive(Debug, Clone, Error)]
pub enum EnvError {
    #[error("LOG_LEVEL contains invalid data (must be \"debug\", \"info\", \"warning\" or \"error\". Received: {log_level}")]
    InvalidLogLevel { log_level: String },
    #[error("Expected PORT to be a 16 bit unsigned integer, got: {port}")]
    InvalidPort { port: String },
    #[error("{variable} is set to an invalid url \"{url}\", error: {error}")]
    InvalidSolverUrl { variable: String, url: String, error: url::ParseError },
}

/////////////////////////////////////////////////////
// Options
/////////////////////////////////////////////////////
#[derive(Debug, Clone)]
pub struct EnvOptions {
    pub log_level: LogLevel,
    pub port: u16,
    pub flaresolverr_url: Option<Url>,
    pub byparr_url: Option<Url>,
    pub trawl_url: Option<Url>,
    pub solverr_url: Option<Url>,
    pub momentarr_url: Option<Url>,
    pub cloudflare_bypass_url: Option<Url>,
    pub flaresolverr_go_url: Option<Url>,
    pub cf_solver_url: Option<Url>,
    pub cf_solver_api_key: Option<String>,
    pub cf_solver_proxy: Option<String>,
}

impl Default for EnvOptions {
    fn default() -> Self {
        Self {
            log_level: LogLevel::Info,
            port: 8191,
            flaresolverr_url: None,
            byparr_url: None,
            trawl_url: None,
            solverr_url: None,
            momentarr_url: None,
            cloudflare_bypass_url: None,
            flaresolverr_go_url: None,
            cf_solver_url: None,
            cf_solver_api_key: None,
            cf_solver_proxy: None,
        }
    }
}

impl EnvOptions {
    pub fn from_env() -> Result<Self, EnvError> {
        let default = EnvOptions::default();

        let log_level = Self::parse_log_level()?;
        let port = Self::parse_port()?;
        let flaresolverr_url = Self::parse_url("FLARESOLVERR_URL")?;
        let byparr_url = Self::parse_url("BYPARR_URL")?;
        let trawl_url = Self::parse_url("TRAWL_URL")?;
        let solverr_url = Self::parse_url("SOLVERR_URL")?;
        let momentarr_url = Self::parse_url("MOMENTARR_URL")?;
        let cloudflare_bypass_url = Self::parse_url("CLOUDFLARE_BYPASS_URL")?;
        let flaresolverr_go_url = Self::parse_url("FLARESOLVERR_GO_URL")?;
        let cf_solver_url = Self::parse_url("CF_SOLVER_URL")?;
        let cf_solver_api_key = Self::parse_optional_string("CF_SOLVER_API_KEY");
        let cf_solver_proxy = Self::parse_optional_string("CF_SOLVER_PROXY");

        if flaresolverr_url.is_none()
            && byparr_url.is_none()
            && trawl_url.is_none()
            && solverr_url.is_none()
            && momentarr_url.is_none()
            && cloudflare_bypass_url.is_none()
            && flaresolverr_go_url.is_none()
            && cf_solver_url.is_none()
        {
            warning!("No solver url set. Configure at least one solver backend URL.");
        }

        Ok(Self {
            log_level: log_level.unwrap_or(default.log_level),
            port: port.unwrap_or(default.port),
            flaresolverr_url,
            byparr_url,
            trawl_url,
            solverr_url,
            momentarr_url,
            cloudflare_bypass_url,
            flaresolverr_go_url,
            cf_solver_url,
            cf_solver_api_key,
            cf_solver_proxy,
        })
    }

    fn parse_log_level() -> Result<Option<LogLevel>, EnvError> {
        let Ok(log_level) = env::var("LOG_LEVEL") else {
            return Ok(None);
        };

        match log_level.to_lowercase().as_str() {
            "debug" | "trace" => Ok(Some(LogLevel::Trace)),
            "info" => Ok(Some(LogLevel::Info)),
            "warning" => Ok(Some(LogLevel::Warn)),
            "error" => Ok(Some(LogLevel::Error)),
            _ => Err(EnvError::InvalidLogLevel { log_level }),
        }
    }

    fn parse_port() -> Result<Option<u16>, EnvError> {
        let Ok(port) = env::var("PORT") else {
            return Ok(None);
        };

        let parsed = port.parse::<u16>()
            .map_err(|_| EnvError::InvalidPort { port })?;
        Ok(Some(parsed))
    }

    fn parse_url(variable: &str) -> Result<Option<Url>, EnvError> {
        let Ok(value) = env::var(variable) else {
            return Ok(None);
        };

        let url = Url::parse(&value).map_err(|error| EnvError::InvalidSolverUrl {
            variable: variable.to_string(),
            url: value,
            error,
        })?;

        Ok(Some(url))
    }

    fn parse_optional_string(variable: &str) -> Option<String> {
        env::var(variable).ok().filter(|value| !value.trim().is_empty())
    }
}
