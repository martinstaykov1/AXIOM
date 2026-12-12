//! Shared gateway state: broker handle, model router, token store and config.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axiom_adapters::ModelAdapter;
use axiom_broker::Broker;
use axiom_core::ids::SessionId;
use axiom_core::labels::DataLabel;
use axiom_core::time::Timestamp;
use serde::Serialize;

use crate::auth::TokenStore;
use crate::config::GatewayConfig;
use crate::error::GatewayError;
use crate::guard::{ContentGuard, GuardProfile};

/// Operator-configured model routes (route id -> adapter). Route ids are the
/// only model identifiers accepted from clients.
#[derive(Default)]
pub struct ModelRouter {
    routes: BTreeMap<String, Arc<dyn ModelAdapter>>,
}

impl std::fmt::Debug for ModelRouter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelRouter")
            .field("routes", &self.routes.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// Public description of a configured model route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelRouteInfo {
    /// Route id clients pass as `model`.
    pub id: String,
    /// Trusted destination classification (`fixture`, `local`, `remote`).
    pub destination: &'static str,
}

impl ModelRouter {
    /// Build a router from operator-configured adapters.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] for empty/duplicate route ids.
    pub fn new(adapters: Vec<Arc<dyn ModelAdapter>>) -> Result<Self, GatewayError> {
        let mut routes = BTreeMap::new();
        for adapter in adapters {
            let id = adapter.id().to_string();
            if id.is_empty() || id.len() > 64 {
                return Err(GatewayError::Internal);
            }
            if routes.insert(id.clone(), adapter).is_some() {
                return Err(GatewayError::Internal);
            }
        }
        Ok(Self { routes })
    }

    /// Look up an adapter by client-visible route id.
    #[must_use]
    pub fn get(&self, route: &str) -> Option<Arc<dyn ModelAdapter>> {
        self.routes.get(route).cloned()
    }

    /// Configured routes, sorted by id.
    #[must_use]
    pub fn summaries(&self) -> Vec<ModelRouteInfo> {
        self.routes
            .values()
            .map(|adapter| ModelRouteInfo {
                id: adapter.id().to_string(),
                destination: adapter.destination().as_str(),
            })
            .collect()
    }

    /// Number of routes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// True if no routes are configured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }
}

/// Gateway shared state (public and admin planes share it through `Arc`).
pub struct AppState {
    /// Execution broker (sole authority for protected effects).
    pub broker: Broker,
    /// Configured model routes.
    pub models: ModelRouter,
    /// Hashed API tokens.
    pub tokens: TokenStore,
    /// Gateway configuration.
    pub config: GatewayConfig,
    /// Gateway start time (trusted clock).
    pub started_at: Timestamp,
    /// Isolated empirical classifier used by the ASSISTANT profile.
    pub guard: Option<Arc<dyn ContentGuard>>,
    /// Per-session provenance label join: the conservative join of the
    /// labels of every resource this session has handled through the
    /// gateway. Starts at INTERNAL/UNTRUSTED and only ever rises, so a
    /// session that read CONFIDENTIAL material carries that label into
    /// later release decisions. In-memory by design for v1.0: a gateway
    /// restart resets joins for persisted sessions (documented limitation).
    pub session_labels: Mutex<BTreeMap<SessionId, DataLabel>>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("models", &self.models)
            .field("config", &self.config)
            .field("started_at", &self.started_at)
            .field("guard", &self.guard.as_ref().map(|guard| guard.id()))
            .finish_non_exhaustive()
    }
}

impl AppState {
    /// Assemble and validate gateway state.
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
    ) -> Result<Arc<Self>, GatewayError> {
        config.validate()?;
        if config.profile == GuardProfile::Assistant && guard.is_none() {
            return Err(GatewayError::Internal);
        }
        Ok(Arc::new(Self {
            broker,
            models,
            tokens,
            config,
            started_at: Timestamp::now_utc(),
            guard,
            session_labels: Mutex::new(BTreeMap::new()),
        }))
    }
}
