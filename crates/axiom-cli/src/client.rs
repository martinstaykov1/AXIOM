//! HTTP clients for the trusted CLI (public health + administrative plane).

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::error::CliError;

fn read_token_file(path: &std::path::Path) -> Result<String, CliError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        CliError::Io(format!(
            "cannot read token file {}: {error}",
            path.display()
        ))
    })?;
    let token = text.trim().to_string();
    if token.is_empty() || token.chars().any(char::is_control) {
        return Err(CliError::Config(format!(
            "token file {} does not contain a valid token",
            path.display()
        )));
    }
    Ok(token)
}

/// Validate/normalize a base URL (no userinfo, no query/fragment).
pub fn normalize_base_url(raw: &str) -> Result<String, CliError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(CliError::Config(
            "URL must start with http:// or https://".to_string(),
        ));
    }
    let authority = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains(char::is_whitespace)
    {
        return Err(CliError::Config(
            "URL must not contain userinfo, query, fragment or whitespace".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Minimal HTTP client used by the CLI.
pub struct ApiClient {
    base_url: String,
    token: Option<String>,
    http: reqwest::Client,
}

impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("base_url", &self.base_url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

impl ApiClient {
    /// Build a client with a bounded timeout and no redirect following.
    ///
    /// # Errors
    ///
    /// Returns [`CliError`] for an invalid URL or client construction failure.
    pub fn new(base_url: &str, token: Option<String>) -> Result<Self, CliError> {
        let base_url = normalize_base_url(base_url)?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .user_agent("axiom-cli/0.1")
            .build()
            .map_err(|_| CliError::Http("cannot construct HTTP client".to_string()))?;
        Ok(Self {
            base_url,
            token,
            http,
        })
    }

    /// GET a JSON value.
    ///
    /// # Errors
    ///
    /// Returns [`CliError::Http`]/[`CliError::Service`] on failure.
    pub async fn get(&self, path: &str) -> Result<Value, CliError> {
        self.request(reqwest::Method::GET, path, None).await
    }

    /// POST a JSON value.
    ///
    /// # Errors
    ///
    /// Returns [`CliError::Http`]/[`CliError::Service`] on failure.
    pub async fn post(&self, path: &str, body: Option<Value>) -> Result<Value, CliError> {
        self.request(reqwest::Method::POST, path, body).await
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, CliError> {
        let url = format!("{}{}", self.base_url, path);
        let mut builder = self.http.request(method, url);
        if let Some(token) = &self.token {
            builder = builder.bearer_auth(token);
        }
        if let Some(body) = body {
            builder = builder.json(&body);
        }
        let response = builder
            .send()
            .await
            .map_err(|error| CliError::Http(sanitize_transport(&error).to_string()))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|_| CliError::Http("cannot read response body".to_string()))?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(CliError::Http(
                "response body exceeds CLI limit".to_string(),
            ));
        }
        let value: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
        if !status.is_success() {
            let code = value
                .get("error")
                .and_then(|error| error.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("http_error")
                .to_string();
            let message = value
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("request failed")
                .to_string();
            return Err(CliError::Service {
                status: status.as_u16(),
                code,
                message,
            });
        }
        Ok(value)
    }
}

fn sanitize_transport(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "request timed out"
    } else if error.is_connect() {
        "connection failed"
    } else if error.is_redirect() {
        "unexpected redirect"
    } else {
        "transport failure"
    }
}

/// Resolve the administrative client from flags or environment/defaults.
///
/// # Errors
///
/// Returns [`CliError::Config`] if no usable URL/token can be resolved.
pub fn admin_client(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
) -> Result<ApiClient, CliError> {
    let url = admin_url
        .or_else(|| std::env::var("AXIOM_ADMIN_URL").ok())
        .unwrap_or_else(|| "http://127.0.0.1:8790".to_string());
    let token = if let Some(path) = admin_token_file {
        read_token_file(&path)?
    } else if let Ok(token) = std::env::var("AXIOM_ADMIN_TOKEN") {
        if token.trim().is_empty() {
            return Err(CliError::Config("AXIOM_ADMIN_TOKEN is empty".to_string()));
        }
        token
    } else {
        read_token_file(std::path::Path::new(".axiom/admin.token"))?
    };
    ApiClient::new(&url, Some(token))
}
