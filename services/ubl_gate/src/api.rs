use crate::{AppState, ClientInfo};
use crate::scope::Scope;
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Extension, Json,
};
use base64::Engine;
use cid::Cid;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use ubl_ai_nrf1::nrf::{self, NrfValue};
use ubl_ai_nrf1::nrf::{cid_from_nrf_bytes, encode_to_vec, json_to_nrf};
use ubl_config::BASE_URL;

/// Normalize a CID extracted from a URL path segment.
/// Handles: percent-encoding (b3%3A… → b3:…) and optional "cid:" prefix.
fn normalize_cid_in_path(raw: &str) -> String {
    let decoded = urlencoding::decode(raw)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| raw.to_string());
    decoded.strip_prefix("cid:").unwrap_or(&decoded).to_string()
}

#[derive(Debug, Deserialize)]
pub struct IngestReq {
    pub payload: Value,
    pub certify: Option<bool>,
}

pub async fn ingest(
    scope: Scope,
    client: Option<Extension<ClientInfo>>,
    Json(req): Json<IngestReq>,
) -> impl IntoResponse {
    let tenant = client
        .as_ref()
        .map(|Extension(ci)| ci.tenant_id.as_str())
        .unwrap_or(&scope.tenant);
    let nrf_val = match json_to_nrf(&req.payload) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let nrf_bytes = match encode_to_vec(&nrf_val) {
        Ok(b) => b,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let cid = cid_from_nrf_bytes(&nrf_bytes);
    if !ubl_ledger::tenant_exists(tenant, &cid).await {
        if let Err(e) = ubl_ledger::tenant_put(tenant, &cid, &nrf_bytes).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
    }
    if req.certify.unwrap_or(false) {
        let _ = ubl_receipt::issue_receipt(&cid, nrf_bytes.len()).await;
    }
    let resp = json!({
        "cid": cid.to_string(),
        "did": format!("did:cid:{}", cid),
        "tenant_id": tenant,
        "bytes_len": nrf_bytes.len(),
        "content_type": "application/x-nrf",
        "url": format!("{}/cid/{}", BASE_URL.as_str(), cid),
        "receipt_url": format!("{}/v1/receipt/{}", BASE_URL.as_str(), cid),
    });
    (StatusCode::OK, Json(resp)).into_response()
}

/// Resolve raw bytes for a CID: try tenant path first, then legacy.
async fn resolve_raw(tenant: &str, cid: &Cid) -> Option<Vec<u8>> {
    if let Some(b) = ubl_ledger::tenant_get_raw(tenant, cid).await {
        return Some(b);
    }
    ubl_ledger::get_raw(cid).await
}

pub async fn get_cid_dispatch(
    scope: Scope,
    client: Option<Extension<ClientInfo>>,
    Path(cid_raw): Path<String>,
) -> impl IntoResponse {
    let cid_str = normalize_cid_in_path(&cid_raw);
    let tenant = client
        .as_ref()
        .map(|Extension(ci)| ci.tenant_id.as_str())
        .unwrap_or(&scope.tenant);
    if let Some(bare) = cid_str.strip_suffix(".json") {
        return get_cid_json_inner(tenant, bare).await;
    }
    get_cid_inner(tenant, &cid_str).await
}

async fn get_cid_inner(tenant: &str, cid_str: &str) -> axum::response::Response {
    let cid = match Cid::try_from(cid_str) {
        Ok(c) => c,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid CID").into_response(),
    };
    match resolve_raw(tenant, &cid).await {
        Some(bytes) => ([(header::CONTENT_TYPE, "application/x-nrf")], bytes).into_response(),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn get_cid_json_inner(tenant: &str, cid_str: &str) -> axum::response::Response {
    let cid = match Cid::try_from(cid_str) {
        Ok(c) => c,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid CID").into_response(),
    };
    let bytes = match resolve_raw(tenant, &cid).await {
        Some(b) => b,
        None => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };
    if let Ok(nrf_val) = nrf::decode_from_slice(&bytes) {
        return (StatusCode::OK, Json(nrf_value_to_json(&nrf_val))).into_response();
    }
    // Fallback: base64 view when NRF decoder can't parse the bytes
    let view = json!({
        "cid": cid.to_string(),
        "content_type": "application/x-nrf",
        "nrf_base64": base64::engine::general_purpose::STANDARD.encode(&bytes),
        "note": "NRF decode failed; returning base64 view."
    });
    Json(view).into_response()
}

fn nrf_value_to_json(v: &NrfValue) -> Value {
    match v {
        NrfValue::Null => Value::Null,
        NrfValue::Bool(b) => Value::Bool(*b),
        NrfValue::Int(i) => json!(*i),
        NrfValue::String(s) => Value::String(s.clone()),
        NrfValue::Bytes(b) => Value::String(format!("0x{}", hex::encode(b))),
        NrfValue::Array(arr) => Value::Array(arr.iter().map(nrf_value_to_json).collect()),
        NrfValue::Map(map) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in map {
                obj.insert(k.clone(), nrf_value_to_json(v));
            }
            Value::Object(obj)
        }
    }
}

pub async fn certify_cid(
    scope: Scope,
    client: Option<Extension<ClientInfo>>,
    Json(payload): Json<Value>,
) -> impl IntoResponse {
    let tenant = client
        .as_ref()
        .map(|Extension(ci)| ci.tenant_id.as_str())
        .unwrap_or(&scope.tenant);
    let cid_str = match payload.get("cid").and_then(|v| v.as_str()) {
        Some(s) => s,
        None => return (StatusCode::BAD_REQUEST, "missing cid").into_response(),
    };
    let cid = match Cid::try_from(cid_str) {
        Ok(c) => c,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid CID").into_response(),
    };
    let bytes = match resolve_raw(tenant, &cid).await {
        Some(b) => b,
        None => return (StatusCode::NOT_FOUND, "content not found").into_response(),
    };
    match ubl_receipt::issue_receipt(&cid, bytes.len()).await {
        Ok(jws) => Json(json!({ "receipt": jws })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("certify failed: {e}"),
        )
            .into_response(),
    }
}

pub async fn get_receipt(
    State(state): State<AppState>,
    scope: Scope,
    _client: Option<Extension<ClientInfo>>,
    Path(cid_raw): Path<String>,
) -> impl IntoResponse {
    let cid_str = normalize_cid_in_path(&cid_raw);

    // First check the receipt chain (populated by /v1/execute)
    // Storage key is scoped: "app:tenant:cid"
    {
        let store = state.receipt_chain.read().unwrap();
        let scoped_key = scope.scoped_cid(&cid_str);
        if let Some(receipt) = store.get(&scoped_key) {
            return (StatusCode::OK, Json(receipt.clone())).into_response();
        }
        // Fallback: try unscoped key (legacy data)
        if let Some(receipt) = store.get(&cid_str) {
            // Legacy receipt — check __tenant_id for backward compat
            let receipt_tenant = receipt
                .get("__tenant_id")
                .and_then(|t| t.as_str())
                .unwrap_or("default");
            if receipt_tenant != scope.tenant {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "receipt not found"})),
                )
                    .into_response();
            }
            let mut clean = receipt.clone();
            if let Some(obj) = clean.as_object_mut() {
                obj.remove("__tenant_id");
            }
            return (StatusCode::OK, Json(clean)).into_response();
        }
    }

    // Fallback: legacy receipt store (ubl_receipt)
    let cid = match Cid::try_from(cid_str.as_str()) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "receipt not found"})),
            )
                .into_response()
        }
    };
    match ubl_receipt::get_receipt(&cid).await {
        Some(jws) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/jose+json")],
            jws,
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "receipt not found"})),
        )
            .into_response(),
    }
}

pub async fn resolve(Json(payload): Json<Value>) -> impl IntoResponse {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    Json(ubl_did::resolve_did_or_cid(id, &ubl_config::BASE_URL))
}

pub async fn well_known_did_json() -> impl IntoResponse {
    Json(ubl_did::runtime_did_document())
}

#[derive(Debug, Deserialize)]
pub struct ExecRequest {
    pub manifest: ubl_runtime::Manifest,
    pub vars: BTreeMap<String, Value>,
}

#[derive(Debug, Serialize)]
pub struct ExecResponse {
    pub cid: String,
    pub artifacts: Value,
    pub dimension_stack: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ExecRbRequest {
    pub chip_b64: String,
    pub inputs: Vec<Value>,
    pub ghost: Option<bool>,
    pub fuel: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct ExecRbResponse {
    pub rc_cid: Option<String>,
    pub steps: u64,
    pub fuel_used: u64,
    pub transition_receipt: Option<Value>,
}

pub async fn execute_rb(
    State(state): State<AppState>,
    Json(req): Json<ExecRbRequest>,
) -> impl IntoResponse {
    let chip =
        match base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &req.chip_b64) {
            Ok(b) => b,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "invalid base64 chip"})),
                )
                    .into_response()
            }
        };
    let rb_req = ubl_runtime::ExecuteRbReq {
        chip,
        inputs: req.inputs,
        ghost: req.ghost,
        fuel: req.fuel,
    };
    match ubl_runtime::execute_rb(&rb_req) {
        Ok(res) => {
            // Store transition receipt for GET /v1/transition/:cid
            if let Some(ref tr) = res.transition_receipt {
                if let Some(cid) = tr.get("cid").and_then(|c| c.as_str()) {
                    let mut store = state.transition_receipts.write().unwrap();
                    store.insert(cid.to_string(), tr.clone());
                    // Also index by rho_cid for lookup convenience
                    if let Some(rho) = tr
                        .get("body")
                        .and_then(|b| b.get("rho_cid"))
                        .and_then(|r| r.as_str())
                    {
                        store.insert(rho.to_string(), tr.clone());
                    }
                }
            }
            let resp = ExecRbResponse {
                rc_cid: res.rc_cid,
                steps: res.steps,
                fuel_used: res.fuel_used,
                transition_receipt: res.transition_receipt,
            };
            (StatusCode::OK, Json(resp)).into_response()
        }
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "execute_rb_failed",
                "detail": e.to_string()
            })),
        )
            .into_response(),
    }
}

pub async fn list_receipts(
    State(state): State<AppState>,
    scope: Scope,
    _client: Option<Extension<ClientInfo>>,
) -> impl IntoResponse {
    let prefix = scope.key_prefix(); // "app:tenant"
    let store = state.receipt_chain.read().unwrap();
    let filtered: serde_json::Map<String, Value> = store
        .iter()
        .filter(|(k, v)| {
            // Match scoped keys "app:tenant:cid"
            if k.starts_with(&prefix) {
                return true;
            }
            // Legacy fallback: match __tenant_id
            v.get("__tenant_id")
                .and_then(|t| t.as_str())
                .map(|t| t == scope.tenant)
                .unwrap_or(scope.tenant == "default")
        })
        .map(|(k, v)| {
            // Strip scope prefix from key for clean output
            let clean_key = k.strip_prefix(&format!("{prefix}:")).unwrap_or(k).to_string();
            let mut clean = v.clone();
            if let Some(obj) = clean.as_object_mut() {
                obj.remove("__tenant_id");
            }
            (clean_key, clean)
        })
        .collect();
    (StatusCode::OK, Json(json!(filtered)))
}

pub async fn audit_report(
    State(state): State<AppState>,
    scope: Scope,
    _client: Option<Extension<ClientInfo>>,
) -> impl IntoResponse {
    let prefix = scope.key_prefix();
    let store = state.receipt_chain.read().unwrap();
    let chain: BTreeMap<String, Value> = store
        .iter()
        .filter(|(k, v)| {
            if k.starts_with(&prefix) {
                return true;
            }
            // Legacy fallback
            v.get("__tenant_id")
                .and_then(|t| t.as_str())
                .map(|t| t == scope.tenant)
                .unwrap_or(scope.tenant == "default")
        })
        .map(|(k, v)| {
            let clean_key = k.strip_prefix(&format!("{prefix}:")).unwrap_or(k).to_string();
            let mut clean = v.clone();
            if let Some(obj) = clean.as_object_mut() {
                obj.remove("__tenant_id");
            }
            (clean_key, clean)
        })
        .collect();
    let report = crate::audit::generate_report(&chain);
    (StatusCode::OK, Json(json!(report)))
}

pub async fn get_transition(
    State(state): State<AppState>,
    Path(cid_raw): Path<String>,
) -> impl IntoResponse {
    let cid = normalize_cid_in_path(&cid_raw);
    let store = state.transition_receipts.read().unwrap();
    match store.get(&cid) {
        Some(envelope) => (StatusCode::OK, Json(envelope.clone())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "transition_not_found",
                "cid": cid
            })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct ExecRequestFull {
    pub manifest: ubl_runtime::Manifest,
    pub vars: BTreeMap<String, Value>,
    pub ghost: Option<bool>,
}

pub async fn execute_runtime(
    State(state): State<AppState>,
    scope: Scope,
    client: Option<Extension<ClientInfo>>,
    Json(req): Json<ExecRequestFull>,
) -> impl IntoResponse {
    let cfg = ubl_runtime::ExecuteConfig {
        version: "0.1.0".into(),
    };

    // Kid-scope check: if client has allowed_kids, verify active signing kid
    if let Some(Extension(ref ci)) = client {
        let active_kid = &state.keys.active_kid;
        if !ci.kid_allowed(active_kid) {
            return (StatusCode::FORBIDDEN, Json(json!({
                "error": "kid_scope_denied",
                "detail": format!("client '{}' not authorized for kid '{}'", ci.client_id, active_kid)
            }))).into_response();
        }
    }

    // Read prev_tip and seen_cids for chaining + idempotency
    let prev_tip = state.last_tip.read().unwrap().clone();
    let seen_snapshot = state.seen_cids.read().unwrap().clone();
    let ghost = req.ghost.unwrap_or(false);

    let opts = ubl_runtime::RunOpts {
        prev_tip: prev_tip.as_deref(),
        ghost,
        keys: &state.keys,
        seen: Some(&seen_snapshot),
        logline: None,
    };

    match ubl_runtime::run_with_receipts(&req.manifest, &req.vars, &cfg, &opts) {
        Ok(run) => {
            // Store receipts + update seen_cids + update last_tip (unless ghost)
            if !run.ghost {
                let mut store = state.receipt_chain.write().unwrap();
                // Store with scoped keys: "app:tenant:cid"
                for (cid, val) in [
                    (&run.wa.body_cid, serde_json::to_value(&run.wa).unwrap()),
                    (&run.wf.body_cid, serde_json::to_value(&run.wf).unwrap()),
                ] {
                    let scoped_key = scope.scoped_cid(cid);
                    store.insert(scoped_key, val.clone());
                    // Also store unscoped for legacy compat
                    store.insert(cid.clone(), val);
                }
                if let Some(ref tr) = run.transition {
                    let v = serde_json::to_value(tr).unwrap();
                    let scoped_key = scope.scoped_cid(&tr.body_cid);
                    store.insert(scoped_key, v.clone());
                    store.insert(tr.body_cid.clone(), v);
                }
            }

            // Track idempotency key: pipeline:inputs_raw_cid
            {
                let inputs_cid = run
                    .wa
                    .body
                    .get("inputs_raw_cid")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let pipeline = run
                    .wa
                    .body
                    .get("intention")
                    .and_then(|v| v.get("pipeline"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let key = format!("{pipeline}:{inputs_cid}");
                let mut seen = state.seen_cids.write().unwrap();
                seen.insert(key);
            }

            // Update tip
            *state.last_tip.write().unwrap() = Some(run.tip_cid.clone());

            // Get artifacts from the WF body (already computed inside run_with_receipts)
            let decision = run.wf.body.get("decision").cloned().unwrap_or(json!(null));
            let dimension_stack = run
                .wf
                .body
                .get("dimension_stack")
                .cloned()
                .unwrap_or(json!([]));

            let resp = json!({
                "cid": run.tip_cid,
                "tip_cid": run.tip_cid,
                "decision": decision,
                "dimension_stack": dimension_stack,
                "ghost": run.ghost,
                "receipts": {
                    "wa": run.wa,
                    "transition": run.transition,
                    "wf": run.wf,
                },
                "url": format!("{}/v1/receipt/{}", BASE_URL.as_str(), run.tip_cid),
            });
            (StatusCode::OK, Json(resp)).into_response()
        }
        Err(e) => {
            let detail = e.to_string();
            let status = if detail.contains("duplicate request") {
                StatusCode::CONFLICT
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            (
                status,
                Json(json!({
                    "error": "execute_failed",
                    "detail": detail
                })),
            )
                .into_response()
        }
    }
}

// ── Chip API ───────────────────────────────────────────────────

/// Valid chip types that can be created via POST /v1/chips.
const CHIP_TYPES: &[&str] = &[
    "ubl/app",
    "ubl/tenant",
    "ubl/user",
    "ubl/invite",
    "ubl/verification",
    "ubl/token",
    "ubl/chip",
];

#[derive(Debug, Deserialize)]
pub struct CreateChipRequest {
    /// Chip type (e.g. "ubl/app", "ubl/tenant")
    #[serde(rename = "@type")]
    pub chip_type: String,
    /// Parent CIDs for chaining (e.g. app CID when creating a tenant)
    #[serde(default)]
    pub parents: Vec<String>,
    /// The chip body — must contain at least "id"
    pub body: Value,
}

/// POST /v1/chips — create a new chip (everything is a chip).
pub async fn create_chip(
    State(state): State<AppState>,
    _scope: Scope,
    _client: Option<Extension<ClientInfo>>,
    Json(req): Json<CreateChipRequest>,
) -> impl IntoResponse {
    // Validate chip type
    if !CHIP_TYPES.contains(&req.chip_type.as_str()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "invalid_chip_type",
                "detail": format!("type '{}' not in {:?}", req.chip_type, CHIP_TYPES)
            })),
        )
            .into_response();
    }

    // Body must have an "id" field
    if req.body.get("id").and_then(|v| v.as_str()).is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "missing_id",
                "detail": "chip body must contain an 'id' field"
            })),
        )
            .into_response();
    }

    // Validate parent CIDs exist (if provided)
    for parent in &req.parents {
        if state.chip_store.get(parent).is_none() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": "parent_not_found",
                    "detail": format!("parent chip '{}' does not exist", parent)
                })),
            )
                .into_response();
        }
    }

    // Merge @type into body for canonical storage
    let mut body = req.body.clone();
    if let Some(obj) = body.as_object_mut() {
        obj.insert("@type".to_string(), json!(req.chip_type));
    }

    match state.chip_store.create(&req.chip_type, req.parents, body, &state.keys) {
        Ok(receipt) => {
            let resp = json!({
                "cid": receipt.body_cid,
                "t": receipt.t,
                "body": receipt.body,
                "proof": receipt.proof,
                "parents": receipt.parents,
            });
            (StatusCode::CREATED, Json(resp)).into_response()
        }
        Err(e) => {
            let status = if e.contains("already exists") {
                StatusCode::CONFLICT
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            (status, Json(json!({ "error": "chip_create_failed", "detail": e }))).into_response()
        }
    }
}

/// GET /v1/chips/:cid — get a chip by CID.
pub async fn get_chip(
    State(state): State<AppState>,
    Path(cid_raw): Path<String>,
) -> impl IntoResponse {
    let cid = normalize_cid_in_path(&cid_raw);
    match state.chip_store.get(&cid) {
        Some(receipt) => (StatusCode::OK, Json(json!({
            "cid": receipt.body_cid,
            "t": receipt.t,
            "body": receipt.body,
            "proof": receipt.proof,
            "parents": receipt.parents,
        }))).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "chip_not_found", "cid": cid})),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct ChipQuery {
    #[serde(rename = "type")]
    pub chip_type: Option<String>,
    pub parent: Option<String>,
}

/// GET /v1/chips?type=ubl/app&parent=cid — list/query chips.
pub async fn list_chips(
    State(state): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<ChipQuery>,
) -> impl IntoResponse {
    let chips = match (&q.chip_type, &q.parent) {
        (Some(t), _) => state.chip_store.by_type(t),
        (_, Some(p)) => state.chip_store.children_of(p),
        _ => {
            // Return all chip types summary
            let mut summary = serde_json::Map::new();
            for t in CHIP_TYPES {
                let count = state.chip_store.by_type(t).len();
                if count > 0 {
                    summary.insert(t.to_string(), json!(count));
                }
            }
            summary.insert("total".to_string(), json!(state.chip_store.len()));
            return (StatusCode::OK, Json(json!({"chips": summary}))).into_response();
        }
    };

    let items: Vec<Value> = chips
        .iter()
        .map(|r| {
            json!({
                "cid": r.body_cid,
                "t": r.t,
                "body": r.body,
                "parents": r.parents,
            })
        })
        .collect();

    (StatusCode::OK, Json(json!({"chips": items, "count": items.len()}))).into_response()
}
