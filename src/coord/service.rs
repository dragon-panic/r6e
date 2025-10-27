use crate::coord::CoordManager;
use axum::{
    extract::State,
    response::Json,
    routing::post,
    Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone)]
pub struct CoordServiceState {
    pub manager: Arc<CoordManager>,
}

#[derive(Debug, Deserialize)]
pub struct AcquireLeaseRequest {
    pub name: String,
    pub ttl_seconds: u64,
}

#[derive(Debug, Serialize)]
pub struct AcquireLeaseResponse {
    pub token: String,
    pub success: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct RenewLeaseRequest {
    pub token: String,
}

#[derive(Debug, Serialize)]
pub struct RenewLeaseResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct ReleaseLeaseRequest {
    pub token: String,
}

#[derive(Debug, Serialize)]
pub struct ReleaseLeaseResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct GetRequest {
    pub key: String,
}

#[derive(Debug, Serialize)]
pub struct GetResponse {
    #[serde(with = "base64_data")]
    pub value: Vec<u8>,
    pub version: u64,
    pub found: bool,
}

#[derive(Debug, Deserialize)]
pub struct PutRequest {
    pub key: String,
    #[serde(with = "base64_data")]
    pub value: Vec<u8>,
}

#[derive(Debug, Serialize)]
pub struct PutResponse {
    pub version: u64,
}

#[derive(Debug, Deserialize)]
pub struct CompareAndSwapRequest {
    pub key: String,
    #[serde(with = "base64_data")]
    pub old_value: Vec<u8>,
    #[serde(with = "base64_data")]
    pub new_value: Vec<u8>,
    pub expected_version: u64,
}

#[derive(Debug, Serialize)]
pub struct CompareAndSwapResponse {
    pub success: bool,
    pub version: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

pub fn router(state: CoordServiceState) -> Router {
    Router::new()
        .route("/coord/lease/acquire", post(acquire_lease))
        .route("/coord/lease/renew", post(renew_lease))
        .route("/coord/lease/release", post(release_lease))
        .route("/coord/get", post(get))
        .route("/coord/put", post(put))
        .route("/coord/cas", post(compare_and_swap))
        .with_state(state)
}

async fn acquire_lease(
    State(state): State<CoordServiceState>,
    Json(req): Json<AcquireLeaseRequest>,
) -> Json<AcquireLeaseResponse> {
    match state.manager.acquire_lease(&req.name, req.ttl_seconds) {
        Ok(token) => Json(AcquireLeaseResponse {
            token,
            success: true,
            error: String::new(),
        }),
        Err(e) => Json(AcquireLeaseResponse {
            token: String::new(),
            success: false,
            error: e.to_string(),
        }),
    }
}

async fn renew_lease(
    State(state): State<CoordServiceState>,
    Json(req): Json<RenewLeaseRequest>,
) -> Json<RenewLeaseResponse> {
    match state.manager.renew_lease(&req.token) {
        Ok(_) => Json(RenewLeaseResponse {
            success: true,
            error: String::new(),
        }),
        Err(e) => Json(RenewLeaseResponse {
            success: false,
            error: e.to_string(),
        }),
    }
}

async fn release_lease(
    State(state): State<CoordServiceState>,
    Json(req): Json<ReleaseLeaseRequest>,
) -> Json<ReleaseLeaseResponse> {
    match state.manager.release_lease(&req.token) {
        Ok(_) => Json(ReleaseLeaseResponse {
            success: true,
            error: String::new(),
        }),
        Err(e) => Json(ReleaseLeaseResponse {
            success: false,
            error: e.to_string(),
        }),
    }
}

async fn get(
    State(state): State<CoordServiceState>,
    Json(req): Json<GetRequest>,
) -> Json<GetResponse> {
    match state.manager.get(&req.key) {
        Some((value, version)) => Json(GetResponse {
            value,
            version,
            found: true,
        }),
        None => Json(GetResponse {
            value: Vec::new(),
            version: 0,
            found: false,
        }),
    }
}

async fn put(
    State(state): State<CoordServiceState>,
    Json(req): Json<PutRequest>,
) -> Json<PutResponse> {
    let version = state.manager.put(&req.key, req.value);
    Json(PutResponse { version })
}

async fn compare_and_swap(
    State(state): State<CoordServiceState>,
    Json(req): Json<CompareAndSwapRequest>,
) -> Json<CompareAndSwapResponse> {
    match state
        .manager
        .compare_and_swap(&req.key, req.old_value, req.new_value, req.expected_version)
    {
        Ok(version) => Json(CompareAndSwapResponse {
            success: true,
            version,
            error: String::new(),
        }),
        Err(e) => Json(CompareAndSwapResponse {
            success: false,
            version: 0,
            error: e.to_string(),
        }),
    }
}

mod base64_data {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(data: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&base64::encode(data))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        base64::decode(&s).map_err(serde::de::Error::custom)
    }
}

mod base64 {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    pub fn encode(data: &[u8]) -> String {
        STANDARD.encode(data)
    }

    pub fn decode(s: &str) -> Result<Vec<u8>, base64::DecodeError> {
        STANDARD.decode(s)
    }
}
