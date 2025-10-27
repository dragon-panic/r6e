use crate::log::LogManager;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone)]
pub struct LogServiceState {
    pub manager: Arc<LogManager>,
}

#[derive(Debug, Deserialize)]
pub struct AppendRequest {
    pub namespace: String,
    pub log_name: String,
    pub partition: u32,
    #[serde(with = "base64_data")]
    pub data: Vec<u8>,
}

#[derive(Debug, Serialize)]
pub struct AppendResponse {
    pub id: u64,
    pub timestamp: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct ReadRequest {
    pub namespace: String,
    pub log_name: String,
    pub partition: u32,
    pub offset: u64,
    pub limit: u32,
}

#[derive(Debug, Serialize)]
pub struct ReadResponse {
    pub records: Vec<Record>,
    pub end_offset: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct ReadFromRequest {
    pub namespace: String,
    pub log_name: String,
    pub partition: u32,
    pub min_id: u64,
    pub limit: u32,
}

#[derive(Debug, Serialize)]
pub struct ReadFromResponse {
    pub records: Vec<Record>,
    pub end_offset: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateLogRequest {
    pub namespace: String,
    pub log_name: String,
    pub partitions: u32,
}

#[derive(Debug, Serialize)]
pub struct CreateLogResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct Record {
    pub id: u64,
    #[serde(with = "base64_data")]
    pub data: Vec<u8>,
    pub timestamp: String,
}

#[derive(Debug, Deserialize)]
pub struct EndOffsetQuery {
    pub namespace: String,
    pub log_name: String,
    pub partition: u32,
}

#[derive(Debug, Serialize)]
pub struct EndOffsetResponse {
    pub end_offset: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

pub fn router(state: LogServiceState) -> Router {
    Router::new()
        .route("/log/create", post(create_log))
        .route("/log/append", post(append))
        .route("/log/read", post(read))
        .route("/log/read_from", post(read_from))
        .route("/log/end_offset", get(end_offset))
        .with_state(state)
}

async fn create_log(
    State(state): State<LogServiceState>,
    Json(req): Json<CreateLogRequest>,
) -> Json<CreateLogResponse> {
    match state.manager.create_log(&req.namespace, &req.log_name, req.partitions) {
        Ok(_) => Json(CreateLogResponse {
            success: true,
            error: String::new(),
        }),
        Err(e) => Json(CreateLogResponse {
            success: false,
            error: e.to_string(),
        }),
    }
}

async fn append(
    State(state): State<LogServiceState>,
    Json(req): Json<AppendRequest>,
) -> Json<AppendResponse> {
    match state.manager.append(&req.namespace, &req.log_name, req.partition, &req.data) {
        Ok(id) => {
            let timestamp = chrono::Utc::now().to_rfc3339();
            Json(AppendResponse {
                id,
                timestamp,
                error: String::new(),
            })
        }
        Err(e) => Json(AppendResponse {
            id: 0,
            timestamp: String::new(),
            error: e.to_string(),
        }),
    }
}

async fn read(
    State(state): State<LogServiceState>,
    Json(req): Json<ReadRequest>,
) -> Json<ReadResponse> {
    match state.manager.read(&req.namespace, &req.log_name, req.partition, req.offset, req.limit) {
        Ok(records) => {
            let records: Vec<Record> = records
                .into_iter()
                .map(|r| Record {
                    id: r.id,
                    data: r.data,
                    timestamp: r.timestamp.to_rfc3339(),
                })
                .collect();

            let end_offset = state
                .manager
                .get_end_offset(&req.namespace, &req.log_name, req.partition)
                .unwrap_or(0);

            Json(ReadResponse {
                records,
                end_offset,
                error: String::new(),
            })
        }
        Err(e) => Json(ReadResponse {
            records: Vec::new(),
            end_offset: 0,
            error: e.to_string(),
        }),
    }
}

async fn read_from(
    State(state): State<LogServiceState>,
    Json(req): Json<ReadFromRequest>,
) -> Json<ReadFromResponse> {
    match state.manager.read_from(&req.namespace, &req.log_name, req.partition, req.min_id, req.limit) {
        Ok(records) => {
            let records: Vec<Record> = records
                .into_iter()
                .map(|r| Record {
                    id: r.id,
                    data: r.data,
                    timestamp: r.timestamp.to_rfc3339(),
                })
                .collect();

            let end_offset = state
                .manager
                .get_end_offset(&req.namespace, &req.log_name, req.partition)
                .unwrap_or(0);

            Json(ReadFromResponse {
                records,
                end_offset,
                error: String::new(),
            })
        }
        Err(e) => Json(ReadFromResponse {
            records: Vec::new(),
            end_offset: 0,
            error: e.to_string(),
        }),
    }
}

async fn end_offset(
    State(state): State<LogServiceState>,
    Query(req): Query<EndOffsetQuery>,
) -> Json<EndOffsetResponse> {
    match state.manager.get_end_offset(&req.namespace, &req.log_name, req.partition) {
        Ok(end_offset) => Json(EndOffsetResponse {
            end_offset,
            error: String::new(),
        }),
        Err(e) => Json(EndOffsetResponse {
            end_offset: 0,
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
