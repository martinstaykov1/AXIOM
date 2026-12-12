//! Gateway assembly and serving.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderValue, Method, header};
use tower_http::cors::{AllowOrigin, CorsLayer};

use axiom_broker::Broker;

use crate::admin::admin_router;
use crate::auth::TokenStore;
use crate::config::GatewayConfig;
use crate::error::GatewayError;
use crate::guard::ContentGuard;
use crate::routes::public_router;
use crate::state::{AppState, ModelRouter};

/// Assembled gateway (public + admin planes).
#[derive(Debug)]
pub struct Gateway {
    state: Arc<AppState>,
}

impl Gateway {
    /// Assemble a gateway from broker, model router, token store and config.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if the configuration is invalid.
    pub fn new(
        broker: Broker,
        models: ModelRouter,
        tokens: TokenStore,
        config: GatewayConfig,
        guard: Option<Arc<dyn ContentGuard>>,
    ) -> Result<Self, GatewayError> {
        Ok(Self {
            state: AppState::new(broker, models, tokens, config, guard)?,
        })
    }

    /// Shared state (used by tests and the CLI).
    #[must_use]
    pub fn state(&self) -> Arc<AppState> {
        Arc::clone(&self.state)
    }

    /// Public router.
    pub fn public_router(&self) -> Router {
        public_router(Arc::clone(&self.state))
    }

    /// Administrative router.
    ///
    /// The dashboard is served by the public listener and calls the separate
    /// admin listener from the browser, so the admin plane carries a narrow CORS
    /// policy limited to the configured public loopback origins. Authentication
    /// is still mandatory for every admin route; CORS adds no authority.
    pub fn admin_router(&self) -> Router {
        admin_router(Arc::clone(&self.state)).layer(admin_cors(&self.state.config))
    }

    /// Bind both listeners without serving yet (used by the CLI so it can
    /// report the actual ephemeral ports before blocking).
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if either listener cannot be bound.
    pub async fn bind(
        &self,
    ) -> Result<
        (
            tokio::net::TcpListener,
            tokio::net::TcpListener,
            GatewayAddrs,
        ),
        GatewayError,
    > {
        let public_listener = tokio::net::TcpListener::bind(self.state.config.public_bind)
            .await
            .map_err(|_| GatewayError::Internal)?;
        let admin_listener = tokio::net::TcpListener::bind(self.state.config.admin_bind)
            .await
            .map_err(|_| GatewayError::Internal)?;
        let public = public_listener
            .local_addr()
            .map_err(|_| GatewayError::Internal)?;
        let admin = admin_listener
            .local_addr()
            .map_err(|_| GatewayError::Internal)?;
        Ok((
            public_listener,
            admin_listener,
            GatewayAddrs { public, admin },
        ))
    }

    /// Serve on already-bound listeners until one fails.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if either server fails.
    pub async fn serve_on(
        self,
        public_listener: tokio::net::TcpListener,
        admin_listener: tokio::net::TcpListener,
    ) -> Result<(), GatewayError> {
        let public = self.public_router();
        let admin = self.admin_router();
        let (public_result, admin_result) = tokio::join!(
            axum::serve(public_listener, public),
            axum::serve(admin_listener, admin)
        );
        public_result.map_err(|_| GatewayError::Internal)?;
        admin_result.map_err(|_| GatewayError::Internal)?;
        Ok(())
    }

    /// Bind both listeners and serve until one fails.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if a listener cannot be bound or a
    /// server fails.
    pub async fn serve(self) -> Result<(), GatewayError> {
        let (public_listener, admin_listener, _addrs) = self.bind().await?;
        self.serve_on(public_listener, admin_listener).await
    }
}

/// Actual bound addresses (useful when the configured port is `0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatewayAddrs {
    /// Public listener address.
    pub public: std::net::SocketAddr,
    /// Administrative listener address.
    pub admin: std::net::SocketAddr,
}

/// CORS policy for the admin plane: only **loopback** origins are allowed (the
/// dashboard may be served on an ephemeral/operator-chosen port, so the exact
/// port cannot be fixed in configuration), with the two required headers. No
/// credentials/cookies are allowed and no authority is added: every admin route
/// still requires the independent admin bearer token, which browsers never
/// attach automatically.
fn admin_cors(_config: &GatewayConfig) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _request_parts| {
            is_loopback_origin(origin)
        }))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .max_age(Duration::from_secs(300))
}

fn is_loopback_origin(origin: &HeaderValue) -> bool {
    let Ok(value) = origin.to_str() else {
        return false;
    };
    for prefix in [
        "http://127.0.0.1",
        "http://localhost",
        "http://[::1]",
        "https://127.0.0.1",
        "https://localhost",
        "https://[::1]",
    ] {
        if let Some(rest) = value.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with(':'))
            && !rest.contains('/')
        {
            return true;
        }
    }
    false
}
