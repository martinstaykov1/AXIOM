//! Gateway assembly and serving.

use std::sync::Arc;

use axum::Router;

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
    pub fn admin_router(&self) -> Router {
        admin_router(Arc::clone(&self.state))
    }

    /// Bind both listeners and serve until one fails.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if either listener cannot be bound or
    /// the server fails.
    pub async fn serve(self) -> Result<(), GatewayError> {
        let public_listener = tokio::net::TcpListener::bind(self.state.config.public_bind)
            .await
            .map_err(|_| GatewayError::Internal)?;
        let admin_listener = tokio::net::TcpListener::bind(self.state.config.admin_bind)
            .await
            .map_err(|_| GatewayError::Internal)?;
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
}
