"use strict";
/*
 * AXIOM gateway console behaviour.
 *
 * Security posture of this file:
 *   - it holds no credentials of its own; the operator enters tokens at runtime
 *     and they live in sessionStorage for this tab only (never localStorage);
 *   - tokens are sent only to the explicitly configured http(s) base URLs, in
 *     the Authorization header, with credentials omitted and redirects refused;
 *   - every server-derived value is written with textContent/createElement,
 *     never with innerHTML, so gateway or error text cannot become markup;
 *   - nothing is polled unless the operator enables the health toggle, and no
 *     approval, stop or action is ever sent automatically.
 *
 * Compiled to ../app.js by `npx tsc -p .`; keep the two files equivalent.
 */
(function () {
    "use strict";
    // -------------------------------------------------------------------------
    // Constants and types
    // -------------------------------------------------------------------------
    const API_TOKEN_KEY = "axiom.dashboard.api-token.v1";
    const ADMIN_TOKEN_KEY = "axiom.dashboard.admin-token.v1";
    const REQUEST_TIMEOUT_MS = 12000;
    const HEALTH_POLL_INTERVAL_MS = 5000;
    const MAX_RENDERED_TEXT = 20000;
    const HEX32 = /^[0-9a-f]{32}$/;
    const HEX64 = /^[0-9a-f]{64}$/;
    class DashboardError extends Error {
        constructor(message, context = {}) {
            super(message);
            this.name = "DashboardError";
            this.status = context.status ?? null;
            this.code = context.code ?? null;
            this.requestId = context.requestId ?? null;
            this.rawText = context.rawText ?? null;
            this.local = context.local ?? false;
        }
    }
    // -------------------------------------------------------------------------
    // Runtime state (in memory; tokens additionally mirror to sessionStorage)
    // -------------------------------------------------------------------------
    let currentConfig = initialConfig();
    let auditLastSeq = null;
    let healthPollTimer = null;
    // -------------------------------------------------------------------------
    // Small DOM and value helpers
    // -------------------------------------------------------------------------
    function getById(id) {
        const node = document.getElementById(id);
        if (node === null) {
            throw new Error("Dashboard element is missing: #" + id);
        }
        return node;
    }
    function create(tag, className, text) {
        const node = document.createElement(tag);
        if (className !== undefined) {
            node.className = className;
        }
        if (text !== undefined) {
            node.textContent = text;
        }
        return node;
    }
    function clear(node) {
        while (node.firstChild !== null) {
            node.removeChild(node.firstChild);
        }
    }
    function isRecord(value) {
        return typeof value === "object" && value !== null && !Array.isArray(value);
    }
    function stringField(record, key) {
        const value = record[key];
        return typeof value === "string" ? value : null;
    }
    /** Render any JSON value as plain text (never as markup). */
    function displayText(value) {
        if (value === null || value === undefined) {
            return "—";
        }
        if (typeof value === "string") {
            return value;
        }
        if (typeof value === "number" || typeof value === "boolean") {
            return String(value);
        }
        try {
            const encoded = JSON.stringify(value);
            return encoded === undefined ? "[unprintable value]" : encoded;
        }
        catch {
            return "[unprintable value]";
        }
    }
    function truncate(value, max) {
        return value.length > max ? value.slice(0, max) + "…[truncated]" : value;
    }
    function rawTextFor(value) {
        try {
            const encoded = JSON.stringify(value);
            return encoded === undefined ? null : truncate(encoded, MAX_RENDERED_TEXT);
        }
        catch {
            return null;
        }
    }
    function errorMessage(error) {
        if (error instanceof Error) {
            return truncate(error.message, 500);
        }
        return "Unknown client error.";
    }
    function countText(value) {
        return typeof value === "number" && Number.isFinite(value) ? String(value) : displayText(value);
    }
    function joinList(value) {
        if (!Array.isArray(value)) {
            return displayText(value);
        }
        if (value.length === 0) {
            return "none";
        }
        return value
            .map((item) => (typeof item === "string" ? item : displayText(item)))
            .join(", ");
    }
    function isAbortError(error) {
        return error instanceof DOMException && error.name === "AbortError";
    }
    function requireHex(value, length, label) {
        const trimmed = value.trim();
        const pattern = length === 32 ? HEX32 : HEX64;
        if (!pattern.test(trimmed)) {
            throw new DashboardError(label + " must be " + String(length) + " lowercase hex characters.", {
                local: true,
            });
        }
        return trimmed;
    }
    function requireInteger(value, label, minimum, maximum) {
        const trimmed = value.trim();
        if (!/^[0-9]+$/.test(trimmed)) {
            throw new DashboardError(label + " must be a whole number.", { local: true });
        }
        const parsed = Number(trimmed);
        if (!Number.isSafeInteger(parsed) || parsed < minimum || parsed > maximum) {
            throw new DashboardError(label + " must be between " + String(minimum) + " and " + String(maximum) + ".", { local: true });
        }
        return parsed;
    }
    // -------------------------------------------------------------------------
    // URL, token and base-URL handling
    // -------------------------------------------------------------------------
    function defaultBaseUrl() {
        const origin = window.location.origin;
        return origin !== "" && origin !== "null" ? origin : "";
    }
    function readSessionTokens() {
        try {
            return {
                apiToken: window.sessionStorage.getItem(API_TOKEN_KEY) ?? "",
                adminToken: window.sessionStorage.getItem(ADMIN_TOKEN_KEY) ?? "",
            };
        }
        catch {
            return { apiToken: "", adminToken: "" };
        }
    }
    function initialConfig() {
        const tokens = readSessionTokens();
        return {
            publicBase: defaultBaseUrl(),
            apiToken: tokens.apiToken,
            adminBase: defaultBaseUrl(),
            adminToken: tokens.adminToken,
        };
    }
    function storeTokens(apiToken, adminToken) {
        try {
            writeSessionToken(API_TOKEN_KEY, apiToken);
            writeSessionToken(ADMIN_TOKEN_KEY, adminToken);
        }
        catch {
            setGlobalStatus("warn", "The browser refused to store tokens for this tab. They are kept in memory until the page is reloaded.");
        }
    }
    function writeSessionToken(key, value) {
        if (value === "") {
            window.sessionStorage.removeItem(key);
        }
        else {
            window.sessionStorage.setItem(key, value);
        }
    }
    function normalizeBaseUrl(raw, label) {
        const value = raw.trim();
        if (value === "") {
            throw new DashboardError(label + " is required.", { local: true });
        }
        let parsed;
        try {
            parsed = new URL(value);
        }
        catch {
            throw new DashboardError(label + ' must be an absolute URL including the scheme, for example "http://127.0.0.1:8787".', { local: true });
        }
        if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
            throw new DashboardError(label + " must use http or https.", { local: true });
        }
        if (parsed.username !== "" || parsed.password !== "") {
            throw new DashboardError(label + " must not contain embedded credentials.", { local: true });
        }
        if (parsed.search !== "" || parsed.hash !== "") {
            throw new DashboardError(label + " must not contain a query string or fragment.", { local: true });
        }
        return parsed.origin + parsed.pathname.replace(/\/+$/, "");
    }
    function joinUrl(base, path) {
        if (base === "") {
            throw new DashboardError("No base URL is configured. Open Connection and apply a base URL first.", { local: true });
        }
        let origin;
        let resolved;
        try {
            origin = new URL(base).origin;
            const root = base.endsWith("/") ? base : base + "/";
            resolved = new URL(path.replace(/^\/+/, ""), root);
        }
        catch {
            throw new DashboardError("The configured base URL is not a valid absolute URL. Re-apply the connection settings.", { local: true });
        }
        if (resolved.origin !== origin) {
            throw new DashboardError("Refused to call a URL outside the configured origin.", { local: true });
        }
        return resolved.toString();
    }
    function apiToken() {
        if (currentConfig.apiToken === "") {
            throw new DashboardError("No API token is set. Enter one in Connection and apply the settings.", {
                local: true,
            });
        }
        return currentConfig.apiToken;
    }
    function adminToken() {
        if (currentConfig.adminToken === "") {
            throw new DashboardError("No admin token is set. Enter one in Connection and apply the settings.", {
                local: true,
            });
        }
        return currentConfig.adminToken;
    }
    // -------------------------------------------------------------------------
    // HTTP
    // -------------------------------------------------------------------------
    async function request(base, path, options = {}) {
        const url = joinUrl(base, path);
        const headers = new Headers();
        headers.set("Accept", "application/json");
        if (options.token !== undefined && options.token !== "") {
            headers.set("Authorization", "Bearer " + options.token);
        }
        let body;
        if (options.body !== undefined) {
            headers.set("Content-Type", "application/json");
            body = JSON.stringify(options.body) ?? "null";
        }
        const controller = new AbortController();
        const timeout = window.setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
        let response;
        try {
            response = await window.fetch(url, {
                method: options.method ?? "GET",
                headers,
                body,
                credentials: "omit",
                cache: "no-store",
                redirect: "error",
                referrerPolicy: "no-referrer",
                signal: controller.signal,
            });
        }
        catch (error) {
            if (isAbortError(error)) {
                throw new DashboardError("The request to " + base + " timed out after " + String(REQUEST_TIMEOUT_MS / 1000) + " s.");
            }
            throw new DashboardError("Could not reach " +
                base +
                ". Check the base URL and that the gateway is running; cross-origin admin calls also require CORS permission from the gateway.");
        }
        finally {
            window.clearTimeout(timeout);
        }
        let text = "";
        try {
            text = await response.text();
        }
        catch {
            text = "";
        }
        let json = null;
        if (text !== "") {
            try {
                json = JSON.parse(text);
            }
            catch {
                json = null;
            }
        }
        if (!response.ok) {
            throw httpFailure(response.status, json, text);
        }
        if (json === null && text !== "") {
            throw new DashboardError("The gateway returned HTTP " + String(response.status) + " with a body that is not JSON.", { status: response.status, rawText: truncate(text, MAX_RENDERED_TEXT) });
        }
        return { status: response.status, json };
    }
    function httpFailure(status, json, text) {
        let code = null;
        let serverMessage = null;
        let requestId = null;
        if (isRecord(json)) {
            const envelope = json["error"];
            if (isRecord(envelope)) {
                code = stringField(envelope, "code");
                serverMessage = stringField(envelope, "message");
                requestId = stringField(envelope, "request_id");
            }
        }
        const known = knownErrorText(code);
        const fallback = fallbackErrorText(status);
        const message = known ?? fallback ?? serverMessage ?? "The gateway returned HTTP " + String(status) + ".";
        return new DashboardError(message, {
            status,
            code,
            requestId,
            rawText: text === "" ? null : truncate(text, MAX_RENDERED_TEXT),
        });
    }
    const ERROR_TEXT = {
        unauthorized: "The gateway rejected the bearer token (missing or invalid). Paste a valid token in Connection and apply the settings.",
        scope_missing: "The token is valid but lacks the scope this request requires. Ask the operator for a token with the needed scopes.",
        admin_disabled: "The administrative plane is disabled on this gateway (no admin credential configured).",
        admin_auth_failure: "The administrative credential was rejected.",
        session_not_found: "No session with that id is visible to this token.",
        operation_not_found: "No receipt with that operation id is visible to this token.",
        approval_not_found: "No approval request with that id exists, or it has already been resolved.",
        invalid_session_id: "The session id must be 32 lowercase hex characters.",
        invalid_operation_id: "The operation id must be 32 lowercase hex characters.",
        invalid_approval_id: "The approval request id must be 64 lowercase hex characters.",
        invalid_json: "The gateway rejected the request body as invalid JSON for this endpoint.",
        invalid_content_type: "The gateway requires an application/json request body.",
        invalid_action: "The action is not part of the closed action schema, or one of its fields is out of range.",
        invalid_query: "The query parameters are invalid.",
        payload_too_large: "The request body exceeded the gateway's configured limit.",
        rate_limited: "The gateway rate-limited the request. Wait before trying again.",
        session_inactive: "The session is no longer active. Create a new session instead of proposing to this one.",
        authority_changed: "The authorization state changed while the request was in flight. Re-read the audit log and retry only with operator intent.",
        shutdown: "The gateway has acknowledged an emergency stop; protected effects are denied.",
        approval_invalid: "The approval is expired, replayed, or bound to a different action.",
        mandatory_prohibition: "An operator-owned mandatory prohibition applies to this action.",
        default_deny: "No authority matched this action, so it was denied by default.",
        capability_missing: "No capability exists for this action scope.",
        capability_expired: "Matching capabilities are all expired.",
        capability_exhausted: "Matching capabilities are all exhausted.",
        capability_revoked: "Matching capabilities were revoked.",
        constraint_violation: "A bounded argument or confidentiality constraint was violated.",
        policy_version_mismatch: "The policy version or digest bound to the request is stale.",
        approval_required: "A human approval is required before this effect may commit.",
        label_violation: "Information-flow label rules forbid this release.",
        invalid_proposal: "The proposal itself is invalid, so nothing was attempted.",
        internal_error: "The gateway reported an internal error. Quote the request id when inspecting its logs.",
    };
    const DENY_TEXT = {
        default_deny: "No explicit authority matched the action, so it was denied by default.",
        session_invalid: "The session is unknown, closed, stopped, or belongs to another principal.",
        shutdown: "An emergency stop barrier is acknowledged.",
        mandatory_prohibition: "An operator-owned mandatory prohibition applies; approval cannot override it.",
        capability_missing: "No capability exists for this action scope.",
        capability_expired: "Matching capabilities are all expired.",
        capability_exhausted: "Matching capabilities are all exhausted.",
        capability_revoked: "Matching capabilities were revoked.",
        constraint_violation: "A bounded argument or confidentiality constraint was violated.",
        policy_version_mismatch: "The policy version or digest is stale or inconsistent.",
        approval_required: "A human approval is required before this effect may commit.",
        approval_invalid: "The approval supplied is expired, replayed, or bound to a different action.",
        label_violation: "Information-flow label rules forbid the release.",
        invalid_proposal: "The proposal itself is invalid, so nothing was attempted.",
    };
    const APPROVAL_REASON_TEXT = {
        mandatory_operation: "Operator policy requires a fresh human approval for this operation class.",
        untrusted_control: "Untrusted third-party content influenced the action's control flow.",
        grant_constraint: "The matched grant requires approval when the context is untrusted.",
    };
    function knownErrorText(code) {
        if (code === null) {
            return null;
        }
        return Object.prototype.hasOwnProperty.call(ERROR_TEXT, code) ? ERROR_TEXT[code] : null;
    }
    function knownDenyText(code) {
        if (code === null) {
            return null;
        }
        return Object.prototype.hasOwnProperty.call(DENY_TEXT, code) ? DENY_TEXT[code] : null;
    }
    function knownApprovalReasonText(reason) {
        if (reason === null) {
            return null;
        }
        return Object.prototype.hasOwnProperty.call(APPROVAL_REASON_TEXT, reason)
            ? APPROVAL_REASON_TEXT[reason]
            : null;
    }
    function fallbackErrorText(status) {
        switch (status) {
            case 400:
                return "The gateway rejected the request as malformed.";
            case 401:
                return "The gateway did not accept the bearer token.";
            case 403:
                return "The token is not permitted to perform this request.";
            case 404:
                return "The requested resource was not found for this token.";
            case 409:
                return "The gateway rejected the request because the current state conflicts with it.";
            case 413:
                return "The request body is too large.";
            case 429:
                return "The gateway rate-limited the request.";
            case 500:
                return "The gateway reported an internal error.";
            case 502:
                return "The gateway's upstream call failed.";
            case 503:
                return "The gateway is temporarily unavailable (a safety component failed closed).";
            default:
                return null;
        }
    }
    // -------------------------------------------------------------------------
    // Rendering helpers (text only; no HTML parsing of server data)
    // -------------------------------------------------------------------------
    function setGlobalStatus(tone, message) {
        const status = getById("global-status");
        status.dataset.tone = tone;
        status.textContent = message;
    }
    function failureSummary(error) {
        if (error instanceof DashboardError) {
            const parts = [error.message.replace(/\.$/, "")];
            if (error.code !== null) {
                parts.push("code " + error.code);
            }
            if (error.status !== null) {
                parts.push("HTTP " + String(error.status));
            }
            if (error.requestId !== null) {
                parts.push("request id " + error.requestId);
            }
            return parts.join("; ") + ".";
        }
        return errorMessage(error);
    }
    function setReadout(id, value, state) {
        const node = getById(id);
        node.textContent = value;
        node.dataset.state = state;
    }
    function renderEmpty(container, message) {
        delete container.dataset.tone;
        clear(container);
        container.appendChild(create("p", "result__empty", message));
    }
    function renderResult(container, tone, title, rows, notes = [], raw = undefined) {
        container.dataset.tone = tone;
        clear(container);
        container.appendChild(create("p", "result__title", title));
        if (rows.length > 0) {
            const list = create("dl");
            for (const row of rows) {
                list.appendChild(create("dt", undefined, row.label));
                list.appendChild(create("dd", row.mono === true ? "mono" : undefined, row.value));
            }
            container.appendChild(list);
        }
        for (const note of notes) {
            container.appendChild(create("p", "result__note", note));
        }
        if (raw !== undefined) {
            const details = create("details", "raw");
            details.appendChild(create("summary", undefined, "Raw response"));
            details.appendChild(create("pre", undefined, renderRaw(raw)));
            container.appendChild(details);
        }
    }
    function renderRaw(value) {
        if (typeof value === "string") {
            return truncate(value, MAX_RENDERED_TEXT);
        }
        try {
            const encoded = JSON.stringify(value, null, 2);
            return truncate(encoded === undefined ? displayText(value) : encoded, MAX_RENDERED_TEXT);
        }
        catch {
            return "[unprintable response]";
        }
    }
    function renderFailure(container, error) {
        if (error instanceof DashboardError) {
            const rows = [];
            if (error.code !== null) {
                rows.push({ label: "Error code", value: error.code, mono: true });
            }
            if (error.status !== null) {
                rows.push({ label: "HTTP status", value: String(error.status) });
            }
            if (error.requestId !== null) {
                rows.push({ label: "Request id", value: error.requestId, mono: true });
            }
            let note;
            if (error.local) {
                note = "Validation failed in this browser; the request was not sent.";
            }
            else if (error.status === null && error.rawText === null) {
                note = "No HTTP error envelope was received. Check the base URL, the gateway process, and browser CORS rules.";
            }
            else if (error.status === null) {
                note = "The response could not be interpreted as a gateway error envelope.";
            }
            else {
                note = "The code and request id above come from the gateway's error envelope.";
            }
            renderResult(container, "error", error.message, rows, [note], error.rawText ?? undefined);
        }
        else {
            renderResult(container, "error", "The console hit an unexpected client error.", [], [errorMessage(error)]);
        }
    }
    // -------------------------------------------------------------------------
    // Connection settings and session-scoped tokens
    // -------------------------------------------------------------------------
    function fillConnectionForm(config) {
        getById("public-base").value = config.publicBase;
        getById("admin-base").value = config.adminBase;
        getById("api-token").value = config.apiToken;
        getById("admin-token").value = config.adminToken;
    }
    function updateConnectionSummary() {
        getById("connection-public").textContent =
            "Public plane: " + currentConfig.publicBase + (currentConfig.apiToken === "" ? " (no API token)" : " (API token set)");
        getById("connection-admin").textContent =
            "Admin plane: " + currentConfig.adminBase + (currentConfig.adminToken === "" ? " (no admin token)" : " (admin token set)");
    }
    function applyConnection() {
        try {
            const publicBase = normalizeBaseUrl(getById("public-base").value, "Public API base URL");
            const adminBase = normalizeBaseUrl(getById("admin-base").value, "Admin API base URL");
            const apiTokenValue = getById("api-token").value.trim();
            const adminTokenValue = getById("admin-token").value.trim();
            currentConfig = {
                publicBase,
                apiToken: apiTokenValue,
                adminBase,
                adminToken: adminTokenValue,
            };
            storeTokens(apiTokenValue, adminTokenValue);
            fillConnectionForm(currentConfig);
            updateConnectionSummary();
            setGlobalStatus("ok", "Connection settings applied for this tab. Tokens are held in session storage and never sent anywhere except the configured base URLs.");
        }
        catch (error) {
            setGlobalStatus("error", failureSummary(error));
        }
    }
    function forgetTokens() {
        currentConfig = { ...currentConfig, apiToken: "", adminToken: "" };
        getById("api-token").value = "";
        getById("admin-token").value = "";
        try {
            window.sessionStorage.removeItem(API_TOKEN_KEY);
            window.sessionStorage.removeItem(ADMIN_TOKEN_KEY);
        }
        catch {
            // Session storage may be unavailable; the in-memory copies are what matter.
        }
        updateConnectionSummary();
        setGlobalStatus("info", "Tokens removed from this tab and from session storage.");
    }
    // -------------------------------------------------------------------------
    // Async button handling
    // -------------------------------------------------------------------------
    async function withBusy(button, task) {
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        try {
            await task();
        }
        finally {
            button.removeAttribute("aria-busy");
            button.disabled = false;
        }
    }
    // -------------------------------------------------------------------------
    // Health
    // -------------------------------------------------------------------------
    async function checkHealth(quiet) {
        setReadout("readout-health", "Checking…", "unknown");
        try {
            const result = await request(currentConfig.publicBase, "healthz");
            const record = isRecord(result.json) ? result.json : {};
            const status = stringField(record, "status") ?? "unknown";
            const service = stringField(record, "service") ?? "gateway";
            const healthy = status === "ok";
            setReadout("readout-health", healthy ? "OK" : status, healthy ? "ok" : "warn");
            getById("readout-health").title = service;
            if (!quiet) {
                setGlobalStatus(healthy ? "ok" : "warn", "Health check reached " + currentConfig.publicBase + ": " + service + " reports status " + status + ".");
            }
        }
        catch (error) {
            setReadout("readout-health", "Unreachable", "danger");
            getById("readout-health").title = "";
            if (!quiet) {
                setGlobalStatus("error", failureSummary(error));
            }
        }
    }
    function healthPollEnabled() {
        return getById("health-poll").checked;
    }
    function stopHealthPoll() {
        if (healthPollTimer !== null) {
            window.clearTimeout(healthPollTimer);
            healthPollTimer = null;
        }
    }
    function scheduleHealthPoll() {
        healthPollTimer = window.setTimeout(() => {
            healthPollTimer = null;
            void checkHealth(true).then(() => {
                if (healthPollEnabled()) {
                    scheduleHealthPoll();
                }
            });
        }, HEALTH_POLL_INTERVAL_MS);
    }
    // -------------------------------------------------------------------------
    // Administrative status
    // -------------------------------------------------------------------------
    async function loadAdminStatus() {
        const container = getById("admin-status-result");
        if (currentConfig.adminToken === "") {
            setReadout("readout-policy", "Admin token needed", "unknown");
            setReadout("readout-shutdown", "Admin token needed", "unknown");
            setReadout("readout-approvals", "Admin token needed", "unknown");
            renderEmpty(container, "No admin token is set. Enter one in Connection to read broker status; the public API does not expose policy or shutdown state.");
            return;
        }
        renderEmpty(container, "Loading admin status…");
        try {
            const result = await request(currentConfig.adminBase, "admin/status", {
                token: currentConfig.adminToken,
            });
            const root = isRecord(result.json) ? result.json : {};
            const broker = isRecord(root["broker"]) ? root["broker"] : {};
            const gateway = isRecord(root["gateway"]) ? root["gateway"] : {};
            const policyVersion = countText(broker["policy_version"]);
            const shutdown = broker["shutdown_ack"] === true;
            const pending = typeof broker["pending_approvals"] === "number" ? broker["pending_approvals"] : null;
            const uncertain = typeof broker["uncertain_receipts"] === "number" ? broker["uncertain_receipts"] : null;
            const routes = Array.isArray(gateway["routes"]) ? gateway["routes"] : [];
            setReadout("readout-policy", policyVersion, "ok");
            setReadout("readout-shutdown", shutdown ? "Acknowledged" : "Not acknowledged", shutdown ? "danger" : "ok");
            setReadout("readout-approvals", pending === null ? "Unknown" : String(pending), pending !== null && pending > 0 ? "warn" : "ok");
            if (routes.length > 0) {
                setReadout("readout-routes", String(routes.length) + (routes.length === 1 ? " route" : " routes"), "ok");
            }
            const rows = [
                { label: "Policy version", value: policyVersion },
                { label: "Policy digest", value: displayText(broker["policy_digest"]), mono: true },
                { label: "Shutdown barrier", value: shutdown ? "Acknowledged" : "Not acknowledged" },
                { label: "Sessions (total)", value: countText(broker["sessions"]) },
                { label: "Active sessions", value: countText(broker["active_sessions"]) },
                { label: "Pending approvals", value: pending === null ? "unknown" : String(pending) },
                {
                    label: "Uncertain receipts",
                    value: uncertain === null ? "unknown" : String(uncertain),
                },
                { label: "Audit events", value: countText(broker["audit_events"]) },
                { label: "Revocation epoch", value: countText(broker["revocation_epoch"]) },
                { label: "Typed adapters", value: joinList(broker["adapters"]), mono: true },
                { label: "Gateway started at", value: displayText(gateway["started_at"]), mono: true },
                { label: "Issued API tokens", value: countText(gateway["tokens"]) },
                {
                    label: "Admin plane",
                    value: gateway["admin_enabled"] === true ? "enabled" : "disabled",
                },
            ];
            const notes = [];
            const tone = shutdown ? "warn" : uncertain !== null && uncertain > 0 ? "warn" : "info";
            if (shutdown) {
                notes.push("An emergency stop barrier is acknowledged. Protected effects are denied until the gateway restarts.");
            }
            if (uncertain !== null && uncertain > 0) {
                notes.push("Some committed effects have no final outcome. The broker never retries them automatically; inspect the audit log and resolve deliberately.");
            }
            renderResult(container, tone, "Administrative status", rows, notes, result.json);
            if (shutdown) {
                setGlobalStatus("warn", "Admin status loaded: the shutdown barrier is acknowledged.");
            }
            else if (uncertain !== null && uncertain > 0) {
                setGlobalStatus("warn", "Admin status loaded: " + String(uncertain) + " uncertain receipt(s) need operator review.");
            }
            else {
                setGlobalStatus("ok", "Admin status loaded from " + currentConfig.adminBase + ".");
            }
        }
        catch (error) {
            setReadout("readout-policy", "Unavailable", "unknown");
            setReadout("readout-shutdown", "Unavailable", "unknown");
            setReadout("readout-approvals", "Unavailable", "unknown");
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    // -------------------------------------------------------------------------
    // Models
    // -------------------------------------------------------------------------
    async function loadModels() {
        const body = getById("models-body");
        clear(body);
        const loadingRow = create("tr");
        const loadingCell = create("td", "table__empty", "Loading model routes…");
        loadingCell.colSpan = 2;
        loadingRow.appendChild(loadingCell);
        body.appendChild(loadingRow);
        try {
            const result = await request(currentConfig.publicBase, "v1/models", { token: apiToken() });
            const root = isRecord(result.json) ? result.json : {};
            const data = Array.isArray(root["data"]) ? root["data"] : [];
            clear(body);
            if (data.length === 0) {
                const row = create("tr");
                const cell = create("td", "table__empty", "The gateway reports no configured model routes.");
                cell.colSpan = 2;
                row.appendChild(cell);
                body.appendChild(row);
                setReadout("readout-routes", "0 routes", "warn");
                setGlobalStatus("warn", "Model routes loaded: the gateway reports no configured routes.");
                return;
            }
            for (const item of data) {
                const route = isRecord(item) ? item : {};
                const row = create("tr");
                row.appendChild(create("td", "mono", stringField(route, "id") ?? "—"));
                row.appendChild(create("td", undefined, stringField(route, "destination") ?? "—"));
                body.appendChild(row);
            }
            setReadout("readout-routes", String(data.length) + (data.length === 1 ? " route" : " routes"), "ok");
            setGlobalStatus("ok", "Model routes loaded: " + String(data.length) + " configured.");
        }
        catch (error) {
            clear(body);
            const row = create("tr");
            const cell = create("td", "table__empty", "Model routes could not be loaded.");
            cell.colSpan = 2;
            row.appendChild(cell);
            body.appendChild(row);
            setReadout("readout-routes", "Load failed", "danger");
            setGlobalStatus("error", failureSummary(error));
        }
    }
    // -------------------------------------------------------------------------
    // Sessions and actions
    // -------------------------------------------------------------------------
    async function createSession() {
        const container = getById("session-result");
        renderEmpty(container, "Creating session…");
        try {
            const result = await request(currentConfig.publicBase, "v1/sessions", {
                method: "POST",
                token: apiToken(),
            });
            const record = isRecord(result.json) ? result.json : {};
            const sessionId = stringField(record, "id");
            if (sessionId === null) {
                throw new DashboardError("The gateway response did not include a session id.", {
                    rawText: rawTextFor(result.json),
                });
            }
            getById("action-session").value = sessionId;
            const rows = [
                { label: "Session id", value: sessionId, mono: true },
                { label: "State", value: displayText(record["state"]) },
                { label: "Tenant", value: displayText(record["tenant"]), mono: true },
                { label: "Principal", value: displayText(record["principal"]), mono: true },
                { label: "Policy version", value: displayText(record["policy_version"]) },
                { label: "Created at", value: displayText(record["created_at"]), mono: true },
            ];
            renderResult(container, "ok", "Session created", rows, ["The session id is filled into the action composer. Only this tab remembers it."], result.json);
            if (typeof record["policy_version"] === "number") {
                setReadout("readout-policy", String(record["policy_version"]), "ok");
            }
            setGlobalStatus("ok", "Session created and its id placed in the action composer.");
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    async function proposeAction() {
        const container = getById("action-outcome");
        try {
            const sessionId = requireHex(getById("action-session").value, 32, "Session id");
            const rawJson = getById("action-json").value.trim();
            if (rawJson === "") {
                throw new DashboardError("Action JSON is empty. Paste a typed action object.", { local: true });
            }
            let action;
            try {
                action = JSON.parse(rawJson);
            }
            catch (parseError) {
                throw new DashboardError("Not sent: the action editor does not contain valid JSON. " +
                    (parseError instanceof Error ? parseError.message : ""), { local: true });
            }
            if (!isRecord(action)) {
                throw new DashboardError("Not sent: the action must be a single JSON object.", { local: true });
            }
            const token = apiToken();
            renderEmpty(container, "Proposing action…");
            const result = await request(currentConfig.publicBase, "v1/sessions/" + encodeURIComponent(sessionId) + "/actions", { method: "POST", token, body: action });
            renderActionOutcome(container, result.json);
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    function renderActionOutcome(container, json) {
        if (!isRecord(json)) {
            throw new DashboardError("The gateway returned an unexpected action response.", {
                rawText: rawTextFor(json),
            });
        }
        const outcome = stringField(json, "outcome");
        if (outcome === "executed") {
            const receipt = isRecord(json["receipt"]) ? json["receipt"] : {};
            renderExecuted(container, receipt, json);
        }
        else if (outcome === "denied") {
            renderDenied(container, json);
        }
        else if (outcome === "approval_required") {
            renderApprovalRequired(container, json);
        }
        else {
            throw new DashboardError("The gateway returned an unrecognised action outcome: " + displayText(outcome) + ".", { rawText: rawTextFor(json) });
        }
    }
    function receiptRows(receipt) {
        return [
            { label: "Receipt status", value: displayText(receipt["status"]), mono: true },
            { label: "Operation id", value: displayText(receipt["operation_id"]), mono: true },
            { label: "Adapter", value: displayText(receipt["adapter"]), mono: true },
            { label: "Action digest", value: displayText(receipt["action_digest"]), mono: true },
            { label: "Outcome digest", value: displayText(receipt["outcome_digest"]), mono: true },
            { label: "Decided at", value: displayText(receipt["decided_at"]), mono: true },
            { label: "Committed at", value: displayText(receipt["committed_at"]), mono: true },
            { label: "Completed at", value: displayText(receipt["completed_at"]), mono: true },
        ];
    }
    function noteOperationId(receipt) {
        const operationId = stringField(receipt, "operation_id");
        if (operationId !== null) {
            getById("lookup-id").value = operationId;
        }
    }
    function renderExecuted(container, receipt, raw) {
        const status = stringField(receipt, "status") ?? "unknown";
        noteOperationId(receipt);
        const notes = [];
        let tone = "ok";
        let title = "Executed: receipt succeeded";
        if (status === "uncertain") {
            tone = "warn";
            title = "Committed with an uncertain outcome";
            notes.push("The broker committed the effect but did not observe a final adapter outcome. The operation is never retried automatically; inspect the audit log and resolve it deliberately.");
        }
        else if (status === "failed") {
            tone = "warn";
            title = "Executed: the adapter reported failure";
            notes.push("The receipt records a definite adapter failure. Check the adapter and the audit log before any retry.");
        }
        else if (status === "rejected") {
            tone = "warn";
            title = "Rejected before execution";
            notes.push("No effect occurred.");
        }
        else if (status !== "succeeded") {
            tone = "info";
            title = "Executed: receipt status " + status;
        }
        renderResult(container, tone, title, receiptRows(receipt), notes, raw);
        setGlobalStatus(tone === "warn" ? "warn" : "ok", "Action executed with receipt status " + status + ". Operation id: " + displayText(receipt["operation_id"]) + ".");
    }
    function renderDenied(container, raw) {
        const code = isRecord(raw) ? stringField(raw, "code") : null;
        const explanation = knownDenyText(code);
        renderResult(container, "warn", "Denied: no effect occurred", [{ label: "Decision code", value: code ?? "—", mono: true }], [
            explanation ?? "The broker denied the action. This is an authorization outcome, not a transport error.",
            "A denial is the system working as intended; adjusting the proposal is an operator decision.",
        ], raw);
        setGlobalStatus("warn", "Action denied with code " + displayText(code) + ". No effect occurred.");
    }
    function renderApprovalRequired(container, raw) {
        if (!isRecord(raw)) {
            return;
        }
        const request = isRecord(raw["request"]) ? raw["request"] : {};
        const requestId = stringField(request, "request_id");
        if (requestId !== null) {
            getById("approval-id").value = requestId;
        }
        const reason = stringField(request, "reason");
        const rows = [
            { label: "Approval request id", value: requestId ?? "—", mono: true },
            { label: "Reason code", value: reason ?? "—", mono: true },
            { label: "Reason", value: knownApprovalReasonText(reason) ?? "—" },
            { label: "Action digest", value: displayText(request["action_digest"]), mono: true },
            { label: "Policy version", value: displayText(request["policy_version"]) },
            { label: "Policy digest", value: displayText(request["policy_digest"]), mono: true },
            { label: "Expires at", value: displayText(request["expires_at"]), mono: true },
        ];
        renderResult(container, "warn", "Approval required: nothing has executed", rows, [
            "The request id is filled into the administrative plane below. A human must approve this exact action there; this console never approves automatically.",
            "The approval is bound to the action digest and policy version shown above, and it is valid until the expiry time.",
        ], raw);
        setGlobalStatus("warn", "Approval required. Request id " + displayText(requestId) + " was copied to the admin approval field.");
    }
    async function lookupAction() {
        const container = getById("lookup-result");
        try {
            const operationId = requireHex(getById("lookup-id").value, 32, "Operation id");
            renderEmpty(container, "Loading receipt…");
            const result = await request(currentConfig.publicBase, "v1/actions/" + encodeURIComponent(operationId), { token: apiToken() });
            const receipt = isRecord(result.json) ? result.json : {};
            renderReceipt(container, receipt, result.json);
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    function renderReceipt(container, receipt, raw) {
        const status = stringField(receipt, "status") ?? "unknown";
        const tone = status === "succeeded" ? "ok" : status === "uncertain" || status === "failed" ? "warn" : "info";
        const notes = ["Public receipts deliberately omit capability and approval authority records."];
        if (status === "uncertain") {
            notes.push("An uncertain outcome must not be retried blindly; inspect the audit log and adapter state.");
        }
        renderResult(container, tone, "Receipt: " + status, receiptRows(receipt), notes, raw);
        setGlobalStatus(tone === "warn" ? "warn" : "info", "Receipt loaded for operation " + displayText(receipt["operation_id"]) + " with status " + status + ".");
    }
    // -------------------------------------------------------------------------
    // Audit reader
    // -------------------------------------------------------------------------
    function syncAuditNextButton() {
        getById("audit-next").disabled = auditLastSeq === null;
    }
    function tableCell(value, mono) {
        const cell = create("td", mono ? "mono" : undefined, value);
        return cell;
    }
    function hashCell(hash) {
        const cell = create("td", "mono", hash.length > 16 ? hash.slice(0, 16) + "…" : hash);
        if (hash !== "" && hash !== "—") {
            cell.title = hash;
        }
        return cell;
    }
    /** Show the head and tail of a long identifier; the full value stays in the title. */
    function shortIdCell(value) {
        const shortened = value.length > 16 ? value.slice(0, 8) + "…" + value.slice(-4) : value;
        const cell = create("td", "mono", shortened);
        if (value !== "" && value !== "—") {
            cell.title = value;
        }
        return cell;
    }
    async function fetchAudit() {
        const body = getById("audit-body");
        const range = getById("audit-range");
        try {
            const token = apiToken();
            const after = requireInteger(getById("audit-after").value, "After sequence", 0, Number.MAX_SAFE_INTEGER);
            const limit = requireInteger(getById("audit-limit").value, "Limit", 1, 1000);
            clear(body);
            const loadingRow = create("tr");
            const loadingCell = create("td", "table__empty", "Loading audit events…");
            loadingCell.colSpan = 8;
            loadingRow.appendChild(loadingCell);
            body.appendChild(loadingRow);
            range.textContent = "Loading audit events after sequence " + String(after) + "…";
            const path = "v1/audit?after_seq=" +
                encodeURIComponent(String(after)) +
                "&limit=" +
                encodeURIComponent(String(limit));
            const result = await request(currentConfig.publicBase, path, { token });
            const root = isRecord(result.json) ? result.json : {};
            const events = Array.isArray(root["events"]) ? root["events"] : [];
            const tenant = displayText(root["tenant"]);
            clear(body);
            if (events.length === 0) {
                auditLastSeq = null;
                const row = create("tr");
                const cell = create("td", "table__empty", "No audit events after sequence " + String(after) + ".");
                cell.colSpan = 8;
                row.appendChild(cell);
                body.appendChild(row);
                range.textContent = "No events after sequence " + String(after) + " (tenant " + tenant + ").";
                syncAuditNextButton();
                getById("audit-after").value = String(after);
                setGlobalStatus("info", "Audit read returned no events after sequence " + String(after) + ".");
                return;
            }
            let lastSeq = null;
            for (const item of events) {
                const event = isRecord(item) ? item : {};
                const row = create("tr");
                row.appendChild(tableCell(displayText(event["seq"]), true));
                const atCell = tableCell(displayText(event["at"]), true);
                atCell.classList.add("nowrap");
                row.appendChild(atCell);
                row.appendChild(tableCell(displayText(event["kind"]), false));
                row.appendChild(tableCell(displayText(event["decision_code"]), true));
                row.appendChild(shortIdCell(displayText(event["session"])));
                row.appendChild(shortIdCell(displayText(event["operation_id"])));
                row.appendChild(tableCell(displayText(event["detail"]), false));
                row.appendChild(hashCell(displayText(event["hash"])));
                body.appendChild(row);
                const seq = event["seq"];
                if (typeof seq === "number") {
                    lastSeq = seq;
                }
            }
            auditLastSeq = lastSeq;
            syncAuditNextButton();
            if (lastSeq !== null) {
                // after_seq is exclusive: to continue, ask for events after the last
                // sequence number that was actually returned.
                getById("audit-after").value = String(lastSeq);
            }
            range.textContent =
                "Showing " +
                    String(events.length) +
                    " event(s) after sequence " +
                    String(after) +
                    " (tenant " +
                    tenant +
                    ").";
            setGlobalStatus("ok", "Loaded " + String(events.length) + " audit event(s) after sequence " + String(after) + ".");
        }
        catch (error) {
            clear(body);
            const row = create("tr");
            const cell = create("td", "table__empty", "Audit events could not be loaded.");
            cell.colSpan = 8;
            row.appendChild(cell);
            body.appendChild(row);
            range.textContent = "Audit read failed.";
            auditLastSeq = null;
            syncAuditNextButton();
            setGlobalStatus("error", failureSummary(error));
        }
    }
    // -------------------------------------------------------------------------
    // Admin plane operations
    // -------------------------------------------------------------------------
    async function decideApproval(decision) {
        const container = getById("approval-result");
        try {
            const approvalId = requireHex(getById("approval-id").value, 64, "Approval request id");
            const token = adminToken();
            renderEmpty(container, decision === "approve" ? "Approving request…" : "Rejecting request…");
            const result = await request(currentConfig.adminBase, "admin/approvals/" + encodeURIComponent(approvalId) + "/" + decision, { method: "POST", token });
            const record = isRecord(result.json) ? result.json : {};
            const rows = [
                { label: "Approval id", value: displayText(record["approval_id"]), mono: true },
                { label: "Status", value: displayText(record["status"]) },
            ];
            if (record["expires_at"] !== undefined && record["expires_at"] !== null) {
                rows.push({ label: "Expires at", value: displayText(record["expires_at"]), mono: true });
            }
            if (record["approved_by"] !== undefined && record["approved_by"] !== null) {
                rows.push({ label: "Approved by", value: displayText(record["approved_by"]), mono: true });
            }
            renderResult(container, decision === "approve" ? "ok" : "info", decision === "approve" ? "Approval granted" : "Approval rejected", rows, ["Refresh admin status to see the updated pending count."], result.json);
            setGlobalStatus(decision === "approve" ? "ok" : "info", "Approval " + approvalId + (decision === "approve" ? " granted." : " rejected."));
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    async function revokeSession() {
        const container = getById("revoke-result");
        try {
            const sessionId = requireHex(getById("revoke-session").value, 32, "Session id");
            const token = adminToken();
            renderEmpty(container, "Revoking session…");
            const result = await request(currentConfig.adminBase, "admin/sessions/" + encodeURIComponent(sessionId) + "/revoke", { method: "POST", token });
            const record = isRecord(result.json) ? result.json : {};
            renderResult(container, "ok", "Session revoked", [
                { label: "Session id", value: displayText(record["session_id"]), mono: true },
                { label: "State", value: displayText(record["state"]) },
            ], ["Future proposals for this session are denied. Effects already committed are not undone."], result.json);
            setGlobalStatus("ok", "Session " + sessionId + " revoked.");
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    function syncStopButton() {
        getById("stop-gateway").disabled =
            getById("stop-confirm").value !== "STOP";
    }
    async function emergencyStop() {
        const container = getById("stop-result");
        try {
            const token = adminToken();
            renderEmpty(container, "Requesting emergency stop…");
            const result = await request(currentConfig.adminBase, "admin/stop", {
                method: "POST",
                token,
            });
            const record = isRecord(result.json) ? result.json : {};
            const acknowledged = stringField(record, "shutdown") === "acknowledged";
            renderResult(container, acknowledged ? "warn" : "error", acknowledged ? "Emergency stop acknowledged" : "Unexpected stop response", [{ label: "Gateway response", value: displayText(record["shutdown"]) }], acknowledged
                ? [
                    "The durable shutdown barrier is acknowledged. Protected effects are denied until the operator restarts the gateway. The event is recorded in the audit log as shutdown_ack.",
                ]
                : ["The gateway did not confirm the shutdown. Check admin status before assuming the stop took effect."], result.json);
            if (acknowledged) {
                setReadout("readout-shutdown", "Acknowledged", "danger");
                getById("stop-confirm").value = "";
                setGlobalStatus("warn", "Emergency stop acknowledged by the gateway. The shutdown barrier is now active.");
            }
            else {
                setGlobalStatus("warn", "The gateway returned an unexpected emergency-stop response.");
            }
        }
        catch (error) {
            renderFailure(container, error);
            setGlobalStatus("error", failureSummary(error));
        }
    }
    // -------------------------------------------------------------------------
    // Wiring and start-up
    // -------------------------------------------------------------------------
    function wireConnection() {
        getById("connection-form").addEventListener("submit", (event) => {
            event.preventDefault();
            applyConnection();
        });
        getById("forget-tokens").addEventListener("click", forgetTokens);
    }
    function wireReadouts() {
        const healthButton = getById("refresh-health");
        healthButton.addEventListener("click", () => {
            void withBusy(healthButton, async () => {
                await checkHealth(false);
            });
        });
        const adminStatusButton = getById("refresh-admin-status");
        adminStatusButton.addEventListener("click", () => {
            void withBusy(adminStatusButton, loadAdminStatus);
        });
        const pollToggle = getById("health-poll");
        pollToggle.addEventListener("change", () => {
            if (pollToggle.checked) {
                setGlobalStatus("info", "Health polling is on: one unauthenticated GET /healthz every 5 s until you disable it or close the page.");
                void checkHealth(false).then(() => {
                    if (healthPollEnabled()) {
                        scheduleHealthPoll();
                    }
                });
            }
            else {
                stopHealthPoll();
                setGlobalStatus("info", "Health polling is off.");
            }
        });
    }
    function wireSession() {
        const button = getById("create-session");
        button.addEventListener("click", () => {
            void withBusy(button, createSession);
        });
    }
    function wireModels() {
        const button = getById("refresh-models");
        button.addEventListener("click", () => {
            void withBusy(button, loadModels);
        });
    }
    function wireActionComposer() {
        const form = getById("action-form");
        const button = getById("propose-action");
        form.addEventListener("submit", (event) => {
            event.preventDefault();
            void withBusy(button, proposeAction);
        });
        getById("action-json").addEventListener("keydown", (event) => {
            if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
                event.preventDefault();
                form.requestSubmit();
            }
        });
    }
    function wireLookup() {
        const form = getById("lookup-form");
        const button = getById("lookup-action");
        form.addEventListener("submit", (event) => {
            event.preventDefault();
            void withBusy(button, lookupAction);
        });
    }
    function wireAudit() {
        const form = getById("audit-form");
        const fetchButton = getById("fetch-audit");
        form.addEventListener("submit", (event) => {
            event.preventDefault();
            void withBusy(fetchButton, fetchAudit);
        });
        const nextButton = getById("audit-next");
        nextButton.addEventListener("click", () => {
            if (auditLastSeq === null) {
                return;
            }
            getById("audit-after").value = String(auditLastSeq);
            void withBusy(nextButton, fetchAudit).finally(syncAuditNextButton);
        });
    }
    function wireAdmin() {
        const approveButton = getById("approve-approval");
        approveButton.addEventListener("click", () => {
            void withBusy(approveButton, () => decideApproval("approve"));
        });
        const rejectButton = getById("reject-approval");
        rejectButton.addEventListener("click", () => {
            void withBusy(rejectButton, () => decideApproval("reject"));
        });
        const revokeButton = getById("revoke-session-button");
        revokeButton.addEventListener("click", () => {
            void withBusy(revokeButton, revokeSession);
        });
        const stopButton = getById("stop-gateway");
        stopButton.addEventListener("click", () => {
            void withBusy(stopButton, emergencyStop).finally(syncStopButton);
        });
        getById("stop-confirm").addEventListener("input", syncStopButton);
    }
    function init() {
        fillConnectionForm(currentConfig);
        updateConnectionSummary();
        syncStopButton();
        syncAuditNextButton();
        wireConnection();
        wireReadouts();
        wireSession();
        wireModels();
        wireActionComposer();
        wireLookup();
        wireAudit();
        wireAdmin();
        if (currentConfig.apiToken !== "" || currentConfig.adminToken !== "") {
            setGlobalStatus("info", "Restored tokens for this tab from session storage. Base URLs are not persisted; apply them again if this page was reloaded.");
        }
    }
    init();
})();
