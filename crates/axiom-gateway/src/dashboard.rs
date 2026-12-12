//! Static dashboard assets served by the gateway.
//!
//! The dashboard is a plain read/monitoring UI plus explicit operator forms; it
//! has **no execution authority** of its own. All data comes from the same
//! authenticated public/admin HTTP APIs a human would use. The assets are
//! compiled into the binary (`include_str!`), contain no secrets, no inline
//! scripts and no external origins. A strict CSP is attached to every asset
//! response. The shell is intentionally served without authentication (it holds
//! no data); API calls require the operator-entered bearer tokens.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

const INDEX: &str = include_str!("../../../dashboard/index.html");
const APP: &str = include_str!("../../../dashboard/app.js");
const STYLE: &str = include_str!("../../../dashboard/style.css");

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
img-src 'self' data:; connect-src 'self' http://127.0.0.1:* http://localhost:*; \
frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'";

fn asset(content: &'static str, content_type: &'static str) -> Response {
    let mut response = (StatusCode::OK, content).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(CSP),
    );
    headers.insert(
        header::HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    response
}

/// `GET /dashboard/` — dashboard shell.
pub async fn index() -> Response {
    asset(INDEX, "text/html; charset=utf-8")
}

/// `GET /dashboard/app.js` — dashboard behaviour (compiled TypeScript output).
pub async fn app_js() -> Response {
    asset(APP, "text/javascript; charset=utf-8")
}

/// `GET /dashboard/style.css` — dashboard stylesheet.
pub async fn style_css() -> Response {
    asset(STYLE, "text/css; charset=utf-8")
}

/// `GET /favicon.ico` — tiny transparent icon; browsers request this
/// automatically and a 404 would add a cosmetic console error.
pub async fn favicon() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400"),
    );
    headers.insert(
        header::HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// `GET /dashboard` — redirect to the trailing-slash asset root.
pub async fn redirect() -> Response {
    let mut response = StatusCode::PERMANENT_REDIRECT.into_response();
    response
        .headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static("/dashboard/"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_assets_contain_no_secrets_or_inline_scripts() {
        assert!(INDEX.contains("AXIOM"));
        assert!(!INDEX.to_ascii_lowercase().contains("token="));
        assert!(APP.contains("fetch("));
        assert!(STYLE.contains("--bg"));
        for content in [INDEX, APP, STYLE] {
            assert!(!content.contains("http://example.com"));
            assert!(!content.contains("<<<<<<<"));
        }
        assert!(CSP.contains("frame-ancestors 'none'"));
    }
}
