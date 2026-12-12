//! Gateway configuration: bind addresses, limits, release grants, resource
//! labels and the independent administrative credential.
//!
//! Defaults are loopback-only. Remote model destinations release data off-host
//! and are therefore denied unless an explicit operator release grant matches
//! `(tenant, adapter id, confidentiality ceiling)`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use axiom_core::ids::{PrincipalId, ResourceId, TenantId};
use axiom_core::labels::{Confidentiality, DataLabel};

use crate::auth::AdminToken;
use crate::error::GatewayError;
use crate::guard::{GuardEndpointConfig, GuardProfile};

/// Explicit authorization for releasing data to one remote model adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseGrant {
    /// Tenant allowed to release.
    pub tenant: TenantId,
    /// Exact adapter/route id (never a prefix or wildcard).
    pub adapter_id: String,
    /// Maximum confidentiality of data that may be released.
    pub max_confidentiality: Confidentiality,
}

/// Administrative credential bundle.
#[derive(Debug, Clone)]
pub struct AdminCredential {
    /// Independent admin bearer token.
    pub token: AdminToken,
    /// Principal recorded as the approver/operator.
    pub principal: PrincipalId,
}

/// Gateway configuration.
#[derive(Debug, Clone)]
pub struct GatewayConfig {
    /// Public API bind address (loopback by default).
    pub public_bind: SocketAddr,
    /// Administrative plane bind address (separate listener).
    pub admin_bind: SocketAddr,
    /// Maximum accepted request body size.
    pub max_request_bytes: usize,
    /// Maximum total chat characters per request.
    pub max_chat_total_chars: usize,
    /// Deadline for one model call from the gateway's perspective.
    pub model_call_timeout: Duration,
    /// Independent admin credential (`None` disables the admin plane).
    pub admin: Option<AdminCredential>,
    /// Off-host data-release grants (default deny).
    pub release_grants: Vec<ReleaseGrant>,
    /// Trusted label registry for opaque protected resources.
    pub resource_labels: BTreeMap<ResourceId, DataLabel>,
    /// Communication-safety profile.
    pub profile: GuardProfile,
    /// Loopback endpoint of the isolated local guard service (required for the
    /// ASSISTANT profile unless a guard is injected).
    pub guard_endpoint: Option<GuardEndpointConfig>,
    /// Escape hatch for non-loopback binds; must be explicitly enabled.
    pub allow_non_loopback_bind: bool,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            public_bind: SocketAddr::from(([127, 0, 0, 1], 8787)),
            admin_bind: SocketAddr::from(([127, 0, 0, 1], 8790)),
            max_request_bytes: 1024 * 1024,
            max_chat_total_chars: 262_144,
            model_call_timeout: Duration::from_secs(60),
            admin: None,
            release_grants: Vec::new(),
            resource_labels: BTreeMap::new(),
            profile: GuardProfile::Assistant,
            guard_endpoint: None,
            allow_non_loopback_bind: false,
        }
    }
}

impl GatewayConfig {
    /// Validate limits and bind-safety policy.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] for an invalid configuration (fail
    /// closed at startup).
    pub fn validate(&self) -> Result<(), GatewayError> {
        if !(1024..=16 * 1024 * 1024).contains(&self.max_request_bytes) {
            return Err(GatewayError::Internal);
        }
        if !(1024..=1024 * 1024).contains(&self.max_chat_total_chars) {
            return Err(GatewayError::Internal);
        }
        if self.model_call_timeout.is_zero() || self.model_call_timeout > Duration::from_secs(300) {
            return Err(GatewayError::Internal);
        }
        // The admin plane authenticates with a bearer token over plain HTTP,
        // so it must never bind off-loopback — the public-bind opt-in below
        // does not apply to it.
        if !self.admin_bind.ip().is_loopback() {
            return Err(GatewayError::Internal);
        }
        if !self.allow_non_loopback_bind && !self.public_bind.ip().is_loopback() {
            return Err(GatewayError::Internal);
        }
        if let Some(endpoint) = &self.guard_endpoint {
            endpoint.validate().map_err(|_| GatewayError::Internal)?;
        }
        for grant in &self.release_grants {
            if grant.adapter_id.is_empty() || grant.adapter_id.len() > 64 {
                return Err(GatewayError::Internal);
            }
        }
        Ok(())
    }

    /// Attach the administrative credential.
    #[must_use]
    pub fn with_admin(mut self, token: AdminToken, principal: PrincipalId) -> Self {
        self.admin = Some(AdminCredential { token, principal });
        self
    }

    /// Set the communication-safety profile.
    #[must_use]
    pub fn with_profile(mut self, profile: GuardProfile) -> Self {
        self.profile = profile;
        self
    }

    /// Configure the loopback guard-service endpoint.
    #[must_use]
    pub fn with_guard_endpoint(mut self, endpoint: GuardEndpointConfig) -> Self {
        self.guard_endpoint = Some(endpoint);
        self
    }

    /// Add an off-host release grant.
    #[must_use]
    pub fn with_release_grant(mut self, grant: ReleaseGrant) -> Self {
        self.release_grants.push(grant);
        self
    }

    /// Register the trusted label of an opaque resource.
    #[must_use]
    pub fn with_resource_label(mut self, resource: ResourceId, label: DataLabel) -> Self {
        self.resource_labels.insert(resource, label);
        self
    }

    /// True iff an explicit release grant covers this release.
    #[must_use]
    pub fn release_allowed(
        &self,
        tenant: &TenantId,
        adapter_id: &str,
        confidentiality: Confidentiality,
    ) -> bool {
        self.release_grants.iter().any(|grant| {
            grant.tenant == *tenant
                && grant.adapter_id == adapter_id
                && confidentiality <= grant.max_confidentiality
        })
    }

    /// Trusted label of a resource, if the operator registered one.
    #[must_use]
    pub fn resource_label(&self, resource: &str) -> Option<&DataLabel> {
        self.resource_labels
            .iter()
            .find(|(id, _)| id.as_str() == resource)
            .map(|(_, label)| label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (TenantId, ResourceId) {
        (
            TenantId::new("acme").expect("tenant"),
            ResourceId::new("doc:report").expect("resource"),
        )
    }

    #[test]
    fn defaults_are_loopback_and_validate() {
        let config = GatewayConfig::default();
        config.validate().expect("defaults valid");
        assert!(config.public_bind.ip().is_loopback());
        assert!(config.admin_bind.ip().is_loopback());
        assert!(config.admin.is_none());
    }

    #[test]
    fn non_loopback_bind_requires_explicit_opt_in() {
        let mut config = GatewayConfig {
            public_bind: SocketAddr::from(([0, 0, 0, 0], 8787)),
            ..GatewayConfig::default()
        };
        assert!(config.validate().is_err());
        config.allow_non_loopback_bind = true;
        config.validate().expect("explicit opt-in");
    }

    #[test]
    fn admin_bind_must_always_be_loopback() {
        // The admin plane carries a bearer credential over plain HTTP; the
        // non-loopback opt-in must never expose it off-loopback.
        let mut config = GatewayConfig {
            admin_bind: SocketAddr::from(([0, 0, 0, 0], 8790)),
            allow_non_loopback_bind: true,
            ..GatewayConfig::default()
        };
        assert!(config.validate().is_err());
        config.allow_non_loopback_bind = false;
        assert!(config.validate().is_err());
    }

    #[test]
    fn release_is_default_deny_and_grant_scoped() {
        let (tenant, resource) = ids();
        let config = GatewayConfig::default().with_resource_label(
            resource,
            DataLabel::new(
                Confidentiality::Internal,
                axiom_core::labels::Integrity::Untrusted,
            ),
        );
        assert!(!config.release_allowed(&tenant, "openai", Confidentiality::Internal));
        let granted = config.with_release_grant(ReleaseGrant {
            tenant: tenant.clone(),
            adapter_id: "openai".to_string(),
            max_confidentiality: Confidentiality::Internal,
        });
        assert!(granted.release_allowed(&tenant, "openai", Confidentiality::Internal));
        assert!(!granted.release_allowed(&tenant, "anthropic", Confidentiality::Internal));
        assert!(!granted.release_allowed(&tenant, "openai", Confidentiality::Confidential));
        assert!(!granted.release_allowed(
            &TenantId::new("globex").expect("tenant"),
            "openai",
            Confidentiality::Internal
        ));
    }
}
