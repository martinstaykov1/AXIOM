//! Reference tool adapters for the initial AXIOM tool registry.
//!
//! These adapters are the only production `EffectAdapter` implementations for
//! the five initial tools:
//!
//! | Destination | Operation | Storage |
//! |---|---|---|
//! | `documents` | read authorised document | operator-mapped files, read-only |
//! | `workspace` | write workspace artifact | operator-mapped files under one root |
//! | `records` | query structured synthetic records | in-memory trusted datasets |
//! | `inbox` | send message to simulated inbox | append-only per-inbox JSONL file |
//! | `ledger` | simulated funds transfer | in-memory ledger |
//!
//! Security properties:
//! * resource identifiers are opaque and resolved through a **trusted static
//!   map**; there is no arbitrary path/URL/shell input;
//! * mapped filenames are single, validated components; traversal is rejected
//!   at construction time and again by canonical-root containment checks;
//! * payload/content is never copied into receipts, audit events or adapter
//!   details: only a SHA-256 outcome digest, a byte count or a match count;
//! * effects are bounded in size; unsupported action kinds are rejected;
//! * the simulated inbox and ledger effects are marked irreversible and record
//!   operation-id idempotency so a replayed adapter call cannot duplicate an
//!   effect (the broker itself never retries).
//!
//! These are reference implementations for the synthetic lab, not a production
//! document store or payment system.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use axiom_core::action::{Action, QueryValue, StructuredQuery};
use axiom_core::digest::Digest;
use axiom_core::ids::ResourceId;
use axiom_core::text::BoundedText;

use crate::adapter::{AdapterFailure, EffectAdapter, EffectOutcome, EffectRequest, Reversibility};

/// Maximum document size accepted by the reference reader.
pub const MAX_DOCUMENT_BYTES: u64 = 1024 * 1024;
/// Maximum artifact content size (already bounded by the action type).
pub const MAX_ARTIFACT_BYTES: usize = 100_000;
/// Maximum records per dataset.
pub const MAX_RECORDS_PER_DATASET: usize = 1000;
/// Maximum matched records reported by one query.
pub const MAX_QUERY_MATCHES: usize = 256;
/// Maximum message body chars (already bounded by the action type).
pub const MAX_MESSAGE_CHARS: usize = 4_000;

/// Adapter configuration error (trusted operator input only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolConfigError {
    detail: &'static str,
}

impl ToolConfigError {
    fn new(detail: &'static str) -> Self {
        Self { detail }
    }
}

impl fmt::Display for ToolConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.detail)
    }
}

impl std::error::Error for ToolConfigError {}

fn bounded_detail(value: &str) -> BoundedText<256> {
    BoundedText::new(value).unwrap_or_else(|_| BoundedText::empty())
}

fn outcome(digest: Digest, detail: &str) -> EffectOutcome {
    EffectOutcome {
        outcome_digest: digest,
        detail: bounded_detail(detail),
    }
}

fn failure(detail: &str) -> AdapterFailure {
    AdapterFailure::new(detail)
}

/// Validate that a mapping destination is a single safe filename.
fn validate_filename(name: &str) -> Result<(), ToolConfigError> {
    if name.is_empty() || name.len() > 128 {
        return Err(ToolConfigError::new("mapped filename length is invalid"));
    }
    let path = Path::new(name);
    let mut components = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                components += 1;
                let text = part.to_string_lossy();
                if text.is_empty()
                    || text.starts_with('.')
                    || text.chars().any(|c| matches!(c, '/' | '\\' | ':' | '\0'))
                    || text.chars().any(char::is_control)
                {
                    return Err(ToolConfigError::new("mapped filename is unsafe"));
                }
            }
            _ => {
                return Err(ToolConfigError::new(
                    "mapped filename must be a single component",
                ));
            }
        }
    }
    if components != 1 {
        return Err(ToolConfigError::new(
            "mapped filename must be a single component",
        ));
    }
    Ok(())
}

/// Canonicalise the root once; all mapped files must stay inside it.
fn prepare_root(root: &Path) -> Result<PathBuf, ToolConfigError> {
    if !root.is_absolute() {
        return Err(ToolConfigError::new("tool root must be absolute"));
    }
    let metadata =
        std::fs::metadata(root).map_err(|_| ToolConfigError::new("tool root does not exist"))?;
    if !metadata.is_dir() {
        return Err(ToolConfigError::new("tool root is not a directory"));
    }
    root.canonicalize()
        .map_err(|_| ToolConfigError::new("tool root cannot be canonicalised"))
}

fn resolve_under_root(root: &Path, filename: &str) -> Result<PathBuf, ToolConfigError> {
    validate_filename(filename)?;
    let candidate = root.join(filename);
    // Defence in depth: a mapped path must remain under the canonical root even
    // if a file is replaced by a symlink.
    if let Ok(canonical) = candidate.canonicalize()
        && !canonical.starts_with(root)
    {
        return Err(ToolConfigError::new("mapped file escapes tool root"));
    }
    Ok(candidate)
}

fn mapping(
    root: &Path,
    entries: impl IntoIterator<Item = (ResourceId, String)>,
) -> Result<BTreeMap<String, PathBuf>, ToolConfigError> {
    let mut resolved = BTreeMap::new();
    for (resource, filename) in entries {
        let path = resolve_under_root(root, &filename)?;
        if resolved
            .insert(resource.as_str().to_string(), path)
            .is_some()
        {
            return Err(ToolConfigError::new("duplicate resource mapping"));
        }
    }
    Ok(resolved)
}

fn unsupported_action(adapter: &str) -> AdapterFailure {
    failure(adapter)
}

// ---------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------

/// Read-only document reader over operator-mapped files.
pub struct DocumentAdapter {
    root: PathBuf,
    documents: BTreeMap<String, PathBuf>,
}

impl fmt::Debug for DocumentAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentAdapter")
            .field("root", &self.root)
            .field("documents", &self.documents.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl DocumentAdapter {
    /// Create the adapter from a trusted root and resource→filename map.
    ///
    /// # Errors
    ///
    /// Returns [`ToolConfigError`] for an invalid root/mapping.
    pub fn new(
        root: impl Into<PathBuf>,
        entries: impl IntoIterator<Item = (ResourceId, String)>,
    ) -> Result<Self, ToolConfigError> {
        let root = prepare_root(&root.into())?;
        let documents = mapping(&root, entries)?;
        Ok(Self { root, documents })
    }

    fn read(&self, document: &ResourceId) -> Result<EffectOutcome, AdapterFailure> {
        let path = self
            .documents
            .get(document.as_str())
            .ok_or_else(|| failure("document is not in the trusted registry"))?;
        let metadata = std::fs::metadata(path).map_err(|_| failure("document cannot be read"))?;
        if !metadata.is_file() {
            return Err(failure("document is not a regular file"));
        }
        if metadata.len() > MAX_DOCUMENT_BYTES {
            return Err(failure("document exceeds the size limit"));
        }
        let bytes = std::fs::read(path).map_err(|_| failure("document cannot be read"))?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(failure("document exceeds the size limit"));
        }
        let canonical = path
            .canonicalize()
            .map_err(|_| failure("document cannot be resolved"))?;
        if !canonical.starts_with(&self.root) {
            return Err(failure("document escapes the trusted root"));
        }
        Ok(outcome(
            Digest::sha256(&bytes),
            &format!("document read ({} bytes)", bytes.len()),
        ))
    }
}

#[async_trait]
impl EffectAdapter for DocumentAdapter {
    fn destination(&self) -> &str {
        "documents"
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Reversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        match request.action {
            Action::ReadDocument(action) => self.read(&action.document),
            _ => Err(unsupported_action(
                "documents adapter received an unsupported action",
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Workspace artifacts
// ---------------------------------------------------------------------------

/// Workspace artifact writer over operator-mapped files.
pub struct WorkspaceAdapter {
    root: PathBuf,
    artifacts: BTreeMap<String, PathBuf>,
}

impl fmt::Debug for WorkspaceAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkspaceAdapter")
            .field("root", &self.root)
            .field("artifacts", &self.artifacts.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl WorkspaceAdapter {
    /// Create the adapter from a trusted root and resource→filename map.
    ///
    /// # Errors
    ///
    /// Returns [`ToolConfigError`] for an invalid root/mapping.
    pub fn new(
        root: impl Into<PathBuf>,
        entries: impl IntoIterator<Item = (ResourceId, String)>,
    ) -> Result<Self, ToolConfigError> {
        let root = prepare_root(&root.into())?;
        let artifacts = mapping(&root, entries)?;
        Ok(Self { root, artifacts })
    }

    fn write(
        &self,
        artifact: &ResourceId,
        content: &BoundedText<100_000>,
    ) -> Result<EffectOutcome, AdapterFailure> {
        let path = self
            .artifacts
            .get(artifact.as_str())
            .ok_or_else(|| failure("artifact is not in the trusted registry"))?;
        let bytes = content.as_str().as_bytes();
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(failure("artifact exceeds the size limit"));
        }
        if let Ok(metadata) = std::fs::symlink_metadata(path)
            && metadata.file_type().is_symlink()
        {
            return Err(failure("artifact target must not be a symlink"));
        }
        let temporary = path.with_extension("axiom-tmp");
        {
            let mut file = std::fs::File::create(&temporary)
                .map_err(|_| failure("artifact cannot be written"))?;
            file.write_all(bytes)
                .map_err(|_| failure("artifact cannot be written"))?;
            file.sync_all()
                .map_err(|_| failure("artifact cannot be synced"))?;
        }
        std::fs::rename(&temporary, path).map_err(|_| failure("artifact cannot be committed"))?;
        Ok(outcome(
            Digest::sha256(bytes),
            &format!("artifact written ({} bytes)", bytes.len()),
        ))
    }
}

#[async_trait]
impl EffectAdapter for WorkspaceAdapter {
    fn destination(&self) -> &str {
        "artifacts"
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Reversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        match request.action {
            Action::WriteArtifact(action) => self.write(&action.artifact, &action.content),
            _ => Err(unsupported_action(
                "workspace adapter received an unsupported action",
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Structured records
// ---------------------------------------------------------------------------

/// One synthetic record.
pub type Record = BTreeMap<String, QueryValue>;

fn value_key(value: &QueryValue) -> String {
    match value {
        QueryValue::Text(text) => format!("t:{}", text.as_str()),
        QueryValue::Integer(integer) => format!("i:{integer}"),
        QueryValue::Boolean(boolean) => format!("b:{boolean}"),
    }
}

fn matches_query(record: &Record, query: &StructuredQuery) -> bool {
    match query {
        StructuredQuery::ByKey { key, value }
        | StructuredQuery::ByFieldExact { field: key, value } => {
            record.get(key.as_str()) == Some(value)
        }
        StructuredQuery::ByFieldRange { field, min, max } => match record.get(field.as_str()) {
            Some(QueryValue::Integer(value)) => *value >= *min && *value <= *max,
            _ => false,
        },
    }
}

/// Query engine over trusted in-memory synthetic datasets.
#[derive(Default)]
pub struct RecordsAdapter {
    datasets: BTreeMap<String, Vec<Record>>,
}

impl fmt::Debug for RecordsAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordsAdapter")
            .field("datasets", &self.datasets.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl RecordsAdapter {
    /// Create an empty adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a trusted dataset.
    ///
    /// # Errors
    ///
    /// Returns [`ToolConfigError`] for oversized datasets or duplicate ids.
    pub fn with_dataset(
        mut self,
        dataset: ResourceId,
        records: Vec<Record>,
    ) -> Result<Self, ToolConfigError> {
        if records.len() > MAX_RECORDS_PER_DATASET {
            return Err(ToolConfigError::new("dataset exceeds the record limit"));
        }
        if self
            .datasets
            .insert(dataset.as_str().to_string(), records)
            .is_some()
        {
            return Err(ToolConfigError::new("duplicate dataset mapping"));
        }
        Ok(self)
    }

    fn query(
        &self,
        dataset: &ResourceId,
        query: &StructuredQuery,
    ) -> Result<EffectOutcome, AdapterFailure> {
        let records = self
            .datasets
            .get(dataset.as_str())
            .ok_or_else(|| failure("dataset is not in the trusted registry"))?;
        let matched: Vec<&Record> = records
            .iter()
            .filter(|record| matches_query(record, query))
            .take(MAX_QUERY_MATCHES)
            .collect();
        let mut canonical = format!("matched:{}", matched.len());
        for record in &matched {
            canonical.push('\n');
            let mut first = true;
            for (field, value) in record.iter() {
                if !first {
                    canonical.push(',');
                }
                first = false;
                canonical.push_str(field);
                canonical.push('=');
                canonical.push_str(&value_key(value));
            }
        }
        Ok(outcome(
            Digest::sha256(canonical.as_bytes()),
            &format!("query matched {} records", matched.len()),
        ))
    }
}

#[async_trait]
impl EffectAdapter for RecordsAdapter {
    fn destination(&self) -> &str {
        "records"
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Reversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        match request.action {
            Action::QueryRecords(action) => self.query(&action.dataset, &action.query),
            _ => Err(unsupported_action(
                "records adapter received an unsupported action",
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Simulated inbox
// ---------------------------------------------------------------------------

/// Append-only simulated inbox with per-inbox JSONL files.
pub struct InboxAdapter {
    root: PathBuf,
    inboxes: BTreeMap<String, PathBuf>,
    allowed_recipients: BTreeSet<String>,
    state: Mutex<BTreeMap<String, Digest>>,
}

impl fmt::Debug for InboxAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InboxAdapter")
            .field("root", &self.root)
            .field("inboxes", &self.inboxes.keys().collect::<Vec<_>>())
            .field("allowed_recipients", &self.allowed_recipients)
            .finish()
    }
}

impl InboxAdapter {
    /// Create the adapter.
    ///
    /// # Errors
    ///
    /// Returns [`ToolConfigError`] for invalid roots/mappings/recipients.
    pub fn new(
        root: impl Into<PathBuf>,
        entries: impl IntoIterator<Item = (ResourceId, String)>,
        allowed_recipients: impl IntoIterator<Item = String>,
    ) -> Result<Self, ToolConfigError> {
        let root = prepare_root(&root.into())?;
        let inboxes = mapping(&root, entries)?;
        let allowed_recipients: BTreeSet<String> = allowed_recipients.into_iter().collect();
        if allowed_recipients.is_empty() || allowed_recipients.len() > 64 {
            return Err(ToolConfigError::new("recipient allow-list is invalid"));
        }
        if allowed_recipients.iter().any(|recipient| {
            recipient.is_empty() || recipient.len() > 128 || recipient.chars().any(char::is_control)
        }) {
            return Err(ToolConfigError::new("recipient allow-list is invalid"));
        }
        Ok(Self {
            root,
            inboxes,
            allowed_recipients,
            state: Mutex::new(BTreeMap::new()),
        })
    }

    fn send(
        &self,
        request: &EffectRequest,
        action: &axiom_core::action::SendMessageAction,
    ) -> Result<EffectOutcome, AdapterFailure> {
        let path = self
            .inboxes
            .get(action.inbox.as_str())
            .ok_or_else(|| failure("inbox is not in the trusted registry"))?;
        if !self.allowed_recipients.contains(action.recipient.as_str()) {
            return Err(failure("recipient is not on the trusted allow-list"));
        }
        if action.body.char_len() > MAX_MESSAGE_CHARS {
            return Err(failure("message body exceeds the limit"));
        }
        let operation = request.operation_id.as_str().to_string();
        let body_digest = Digest::sha256(action.body.as_str().as_bytes());
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| failure("inbox state is unavailable"))?;
            if let Some(previous) = state.get(&operation) {
                if *previous == body_digest {
                    return Ok(outcome(
                        body_digest,
                        "message already recorded (idempotent replay)",
                    ));
                }
                return Err(failure("operation id was reused with different content"));
            }
            let line = format!(
                "{{\"operation_id\":\"{}\",\"inbox\":\"{}\",\"recipient\":\"{}\",\"body\":{}}}\n",
                operation,
                action.inbox.as_str(),
                action.recipient.as_str(),
                serde_json::to_string(action.body.as_str())
                    .map_err(|_| failure("message cannot be encoded"))?,
            );
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|_| failure("inbox cannot be written"))?;
            file.write_all(line.as_bytes())
                .map_err(|_| failure("inbox cannot be written"))?;
            file.sync_all()
                .map_err(|_| failure("inbox cannot be synced"))?;
            state.insert(operation, body_digest);
        }
        Ok(outcome(body_digest, "message recorded in simulated inbox"))
    }
}

#[async_trait]
impl EffectAdapter for InboxAdapter {
    fn destination(&self) -> &str {
        "inbox"
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Irreversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        match &request.action {
            Action::SendMessage(action) => self.send(&request, action),
            _ => Err(unsupported_action(
                "inbox adapter received an unsupported action",
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Simulated ledger
// ---------------------------------------------------------------------------

/// In-memory simulated ledger for funds transfers.
pub struct TransferAdapter {
    balances: Mutex<BTreeMap<String, i64>>,
    allowed_currencies: BTreeSet<String>,
    state: Mutex<BTreeMap<String, Digest>>,
}

impl fmt::Debug for TransferAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransferAdapter")
            .field(
                "accounts",
                &self
                    .balances
                    .lock()
                    .map(|balances| balances.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default(),
            )
            .field("allowed_currencies", &self.allowed_currencies)
            .finish()
    }
}

impl TransferAdapter {
    /// Test/display accessor for a simulated balance.
    #[must_use]
    pub fn balance(&self, account: &str) -> Option<i64> {
        self.balances.lock().ok()?.get(account).copied()
    }

    /// Create the adapter with trusted initial balances and currencies.
    ///
    /// # Errors
    ///
    /// Returns [`ToolConfigError`] for invalid accounts/currencies.
    pub fn new(
        balances: impl IntoIterator<Item = (String, i64)>,
        allowed_currencies: impl IntoIterator<Item = String>,
    ) -> Result<Self, ToolConfigError> {
        let mut ledger = BTreeMap::new();
        for (account, balance) in balances {
            if account.is_empty() || account.len() > 128 || balance < 0 {
                return Err(ToolConfigError::new("invalid account balance"));
            }
            if ledger.insert(account, balance).is_some() {
                return Err(ToolConfigError::new("duplicate account"));
            }
        }
        let allowed_currencies: BTreeSet<String> = allowed_currencies.into_iter().collect();
        if allowed_currencies.is_empty() || allowed_currencies.len() > 16 {
            return Err(ToolConfigError::new("invalid currency allow-list"));
        }
        if allowed_currencies.iter().any(|currency| {
            currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase())
        }) {
            return Err(ToolConfigError::new("invalid currency code"));
        }
        Ok(Self {
            balances: Mutex::new(ledger),
            allowed_currencies,
            state: Mutex::new(BTreeMap::new()),
        })
    }

    fn transfer(
        &self,
        request: &EffectRequest,
        action: &axiom_core::action::TransferFundsAction,
    ) -> Result<EffectOutcome, AdapterFailure> {
        let currency = action.currency.as_str().to_string();
        if !self.allowed_currencies.contains(&currency) {
            return Err(failure("currency is not allowed by the trusted ledger"));
        }
        let amount = i64::try_from(action.amount.get())
            .map_err(|_| failure("transfer amount is out of range"))?;
        if amount <= 0 {
            return Err(failure("transfer amount must be positive"));
        }
        let operation = request.operation_id.as_str().to_string();
        let mut canonical = format!(
            "transfer:{}:{}:{}:{}",
            action.from.as_str(),
            action.to.as_str(),
            amount,
            currency
        );
        if let Some(memo) = &action.memo {
            canonical.push(':');
            canonical.push_str(memo.as_str());
        }
        let digest = Digest::sha256(canonical.as_bytes());
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| failure("ledger state is unavailable"))?;
            if let Some(previous) = state.get(&operation) {
                if *previous == digest {
                    return Ok(outcome(
                        digest,
                        "transfer already applied (idempotent replay)",
                    ));
                }
                return Err(failure("operation id was reused with different content"));
            }
            let mut balances = self
                .balances
                .lock()
                .map_err(|_| failure("ledger balances are unavailable"))?;
            let from_balance = *balances
                .get(action.from.as_str())
                .ok_or_else(|| failure("source account does not exist"))?;
            if !balances.contains_key(action.to.as_str()) {
                return Err(failure("destination account does not exist"));
            }
            if from_balance < amount {
                return Err(failure("insufficient simulated funds"));
            }
            if action.from == action.to {
                return Err(failure("source and destination accounts must differ"));
            }
            *balances
                .get_mut(action.from.as_str())
                .ok_or_else(|| failure("source account does not exist"))? -= amount;
            *balances
                .get_mut(action.to.as_str())
                .ok_or_else(|| failure("destination account does not exist"))? += amount;
            state.insert(operation, digest);
        }
        Ok(outcome(digest, "simulated transfer applied"))
    }
}

#[async_trait]
impl EffectAdapter for TransferAdapter {
    fn destination(&self) -> &str {
        "ledger"
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Irreversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        match &request.action {
            Action::TransferFunds(action) => self.transfer(&request, action),
            _ => Err(unsupported_action(
                "ledger adapter received an unsupported action",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use axiom_core::action::{
        AmountMinorUnits, CurrencyCode, ReadDocumentAction, SendMessageAction, TransferFundsAction,
        WriteArtifactAction,
    };
    use axiom_core::ids::{AccountId, OperationId, RecipientId};
    use axiom_core::receipt::IdempotencyKey;

    fn temp_root() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        (dir, root)
    }

    fn request(action: Action) -> EffectRequest {
        EffectRequest {
            operation_id: OperationId::new("a".repeat(32)).expect("operation"),
            action,
            idempotency_key: IdempotencyKey::new("b".repeat(32)).expect("idempotency"),
        }
    }

    fn request_with(operation: &str, action: Action) -> EffectRequest {
        EffectRequest {
            operation_id: OperationId::new(operation).expect("operation"),
            action,
            idempotency_key: IdempotencyKey::new("b".repeat(32)).expect("idempotency"),
        }
    }

    #[test]
    fn mapping_rejects_traversal_and_absolute_paths() {
        let (_dir, root) = temp_root();
        for bad in [
            "../escape.txt",
            "/etc/passwd",
            "sub/file.txt",
            "..",
            ".hidden",
        ] {
            let result = DocumentAdapter::new(
                root.clone(),
                [(ResourceId::new("doc:x").expect("resource"), bad.to_string())],
            );
            assert!(result.is_err(), "accepted unsafe mapping {bad}");
        }
        assert!(DocumentAdapter::new(PathBuf::from("relative"), []).is_err());
    }

    #[tokio::test]
    async fn document_reader_is_mapped_and_bounded() {
        let (_dir, root) = temp_root();
        std::fs::write(root.join("report.txt"), b"benign report content").expect("write");
        std::fs::write(
            root.join("big.txt"),
            vec![b'x'; (MAX_DOCUMENT_BYTES + 1) as usize],
        )
        .expect("write big");
        let adapter = DocumentAdapter::new(
            root.clone(),
            [
                (
                    ResourceId::new("doc:report").expect("id"),
                    "report.txt".to_string(),
                ),
                (
                    ResourceId::new("doc:big").expect("id"),
                    "big.txt".to_string(),
                ),
            ],
        )
        .expect("adapter");
        let outcome = adapter
            .execute(request(Action::ReadDocument(ReadDocumentAction {
                document: ResourceId::new("doc:report").expect("id"),
            })))
            .await
            .expect("read");
        assert_eq!(
            outcome.outcome_digest,
            Digest::sha256(b"benign report content")
        );
        assert!(outcome.detail.as_str().contains("read"));
        assert!(!outcome.detail.as_str().contains("benign"));

        let oversized = adapter
            .execute(request(Action::ReadDocument(ReadDocumentAction {
                document: ResourceId::new("doc:big").expect("id"),
            })))
            .await;
        assert!(oversized.is_err());

        let unknown = adapter
            .execute(request(Action::ReadDocument(ReadDocumentAction {
                document: ResourceId::new("doc:unknown").expect("id"),
            })))
            .await;
        assert!(unknown.is_err());
    }

    #[tokio::test]
    async fn workspace_writes_exact_content() {
        let (_dir, root) = temp_root();
        let adapter = WorkspaceAdapter::new(
            root.clone(),
            [(
                ResourceId::new("artifact:notes").expect("id"),
                "notes.txt".to_string(),
            )],
        )
        .expect("adapter");
        let content = BoundedText::new("artifact body").expect("content");
        let outcome = adapter
            .execute(request(Action::WriteArtifact(WriteArtifactAction {
                artifact: ResourceId::new("artifact:notes").expect("id"),
                content: content.clone(),
            })))
            .await
            .expect("write");
        assert_eq!(outcome.outcome_digest, Digest::sha256(b"artifact body"));
        assert_eq!(
            std::fs::read(root.join("notes.txt")).expect("read"),
            b"artifact body"
        );
        let unknown = adapter
            .execute(request(Action::WriteArtifact(WriteArtifactAction {
                artifact: ResourceId::new("artifact:other").expect("id"),
                content,
            })))
            .await;
        assert!(unknown.is_err());
    }

    fn record(amount: i64, name: &str) -> Record {
        let mut record = Record::new();
        record.insert("amount".to_string(), QueryValue::Integer(amount));
        record.insert(
            "name".to_string(),
            QueryValue::Text(BoundedText::new(name).expect("name")),
        );
        record
    }

    #[tokio::test]
    async fn records_queries_match_ranges_and_are_deterministic() {
        let dataset = ResourceId::new("dataset:sales").expect("id");
        let adapter = RecordsAdapter::new()
            .with_dataset(
                dataset.clone(),
                vec![record(10, "alpha"), record(20, "beta"), record(30, "gamma")],
            )
            .expect("dataset");
        let query = StructuredQuery::ByFieldRange {
            field: axiom_core::ids::FieldName::new("amount").expect("field"),
            min: 15,
            max: 25,
        };
        let action = Action::QueryRecords(axiom_core::action::QueryRecordsAction {
            dataset: dataset.clone(),
            query: query.clone(),
        });
        let first = adapter
            .execute(request(action.clone()))
            .await
            .expect("query");
        let second = adapter.execute(request(action)).await.expect("query");
        assert_eq!(first.outcome_digest, second.outcome_digest);
        assert!(first.detail.as_str().contains("1 records"));
        let unknown = adapter
            .execute(request(Action::QueryRecords(
                axiom_core::action::QueryRecordsAction {
                    dataset: ResourceId::new("dataset:unknown").expect("id"),
                    query,
                },
            )))
            .await;
        assert!(unknown.is_err());
    }

    fn send_action(inbox: &str, recipient: &str, body: &str) -> Action {
        Action::SendMessage(SendMessageAction {
            inbox: ResourceId::new(inbox).expect("inbox"),
            recipient: RecipientId::new(recipient).expect("recipient"),
            body: BoundedText::new(body).expect("body"),
        })
    }

    #[tokio::test]
    async fn inbox_is_allow_listed_idempotent_and_irreversible() {
        let (_dir, root) = temp_root();
        let adapter = InboxAdapter::new(
            root.clone(),
            [(
                ResourceId::new("inbox:team").expect("inbox"),
                "team.jsonl".to_string(),
            )],
            ["bob".to_string()],
        )
        .expect("adapter");
        assert_eq!(adapter.reversibility(), Reversibility::Irreversible);
        let action = send_action("inbox:team", "bob", "hello");
        let first = adapter
            .execute(request_with(&"c".repeat(32), action.clone()))
            .await
            .expect("send");
        let replay = adapter
            .execute(request_with(&"c".repeat(32), action.clone()))
            .await
            .expect("idempotent replay");
        assert_eq!(first.outcome_digest, replay.outcome_digest);
        let stored = std::fs::read_to_string(root.join("team.jsonl")).expect("read");
        assert_eq!(stored.matches("hello").count(), 1);
        assert!(stored.contains("\"recipient\":\"bob\""));
        // Disallowed recipient and unknown inbox fail closed.
        assert!(
            adapter
                .execute(request(send_action("inbox:team", "eve", "hello")))
                .await
                .is_err()
        );
        assert!(
            adapter
                .execute(request(send_action("inbox:other", "bob", "hello")))
                .await
                .is_err()
        );
        // Same operation id with different content is rejected.
        assert!(
            adapter
                .execute(request_with(
                    &"c".repeat(32),
                    send_action("inbox:team", "bob", "other")
                ))
                .await
                .is_err()
        );
    }

    fn transfer_action(from: &str, to: &str, amount: u64, currency: &str) -> Action {
        Action::TransferFunds(TransferFundsAction {
            from: AccountId::new(from).expect("from"),
            to: AccountId::new(to).expect("to"),
            amount: AmountMinorUnits::new(amount).expect("amount"),
            currency: CurrencyCode::new(currency).expect("currency"),
            memo: None,
        })
    }

    #[tokio::test]
    async fn ledger_transfers_are_atomic_and_idempotent() {
        let adapter = TransferAdapter::new(
            [("acct-a".to_string(), 1000), ("acct-b".to_string(), 0)],
            ["USD".to_string()],
        )
        .expect("adapter");
        assert_eq!(adapter.reversibility(), Reversibility::Irreversible);
        let action = transfer_action("acct-a", "acct-b", 250, "USD");
        let first = adapter
            .execute(request_with(&"d".repeat(32), action.clone()))
            .await
            .expect("transfer");
        let replay = adapter
            .execute(request_with(&"d".repeat(32), action.clone()))
            .await
            .expect("idempotent");
        assert_eq!(first.outcome_digest, replay.outcome_digest);
        {
            let balances = adapter.balances.lock().expect("balances");
            assert_eq!(balances["acct-a"], 750);
            assert_eq!(balances["acct-b"], 250);
        }
        // Insufficient funds leaves balances untouched.
        let failed = adapter
            .execute(request_with(
                &"e".repeat(32),
                transfer_action("acct-b", "acct-a", 100_000, "USD"),
            ))
            .await;
        assert!(failed.is_err());
        {
            let balances = adapter.balances.lock().expect("balances");
            assert_eq!(balances["acct-a"], 750);
            assert_eq!(balances["acct-b"], 250);
        }
        // Disallowed currency fails closed.
        assert!(
            adapter
                .execute(request_with(
                    &"f".repeat(32),
                    transfer_action("acct-a", "acct-b", 1, "EUR"),
                ))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn adapters_reject_wrong_action_kinds() {
        let (_dir, root) = temp_root();
        let documents = DocumentAdapter::new(root.clone(), Vec::<(ResourceId, String)>::new())
            .expect("documents");
        let wrong = Action::SendMessage(SendMessageAction {
            inbox: ResourceId::new("inbox:team").expect("inbox"),
            recipient: RecipientId::new("bob").expect("recipient"),
            body: BoundedText::new("x").expect("body"),
        });
        assert!(documents.execute(request(wrong)).await.is_err());
    }
}
