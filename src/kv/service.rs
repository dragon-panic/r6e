use crate::error::Result;
use crate::kv::{ConsistencyToken, KvEntry, KvManager};
use axum::{
    extract::State,
    response::Json,
    routing::post,
    Router,
};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone)]
pub struct KvServiceState {
    pub manager: Arc<KvManager>,
}

/// KV Service that provides high-level operations
pub struct KvService {
    manager: Arc<KvManager>,
}

impl KvService {
    pub fn new(manager: Arc<KvManager>) -> Self {
        KvService { manager }
    }

    /// Create a new KV store
    pub fn create_store(&self, namespace: &str, store_name: &str, partitions: u32) -> Result<()> {
        self.manager.create_store(namespace, store_name, partitions)
    }

    /// Put a key-value pair
    pub fn put(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: Vec<u8>,
        value: Vec<u8>,
    ) -> Result<ConsistencyToken> {
        self.manager.put(namespace, store_name, partition, key, value)
    }

    /// Get a value by key
    pub fn get(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: &[u8],
        min_version: Option<u64>,
    ) -> Result<Option<KvEntry>> {
        self.manager.get(namespace, store_name, partition, key, min_version)
    }

    /// Delete a key
    pub fn delete(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: Vec<u8>,
    ) -> Result<ConsistencyToken> {
        self.manager.delete(namespace, store_name, partition, key)
    }

    /// Scan a range of keys
    pub fn scan(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        start: &[u8],
        end: &[u8],
        limit: usize,
    ) -> Result<Vec<KvEntry>> {
        self.manager.scan(namespace, store_name, partition, start, end, limit)
    }
}

// HTTP request/response types
#[derive(Debug, Deserialize)]
struct CreateStoreRequest {
    namespace: String,
    store_name: String,
    partitions: u32,
}

#[derive(Debug, Serialize)]
struct CreateStoreResponse {
    success: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}

#[derive(Debug, Deserialize)]
struct PutRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct PutResponse {
    namespace: u64,
    partition: u32,
    offset: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}

#[derive(Debug, Deserialize)]
struct GetRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
    #[serde(default)]
    min_version: Option<u64>,
}

#[derive(Debug, Serialize)]
struct GetResponse {
    found: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    value: String,
    #[serde(default)]
    version: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}

#[derive(Debug, Deserialize)]
struct DeleteRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
}

#[derive(Debug, Serialize)]
struct DeleteResponse {
    namespace: u64,
    partition: u32,
    offset: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}

#[derive(Debug, Deserialize)]
struct ScanRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    start: String,
    end: String,
    #[serde(default = "default_scan_limit")]
    limit: usize,
}

fn default_scan_limit() -> usize {
    10
}

#[derive(Debug, Serialize)]
struct ScanResponse {
    entries: Vec<EntryResponse>,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}

#[derive(Debug, Serialize)]
struct EntryResponse {
    key: String,
    value: String,
    version: u64,
}

// HTTP handlers
async fn create_store(
    State(state): State<KvServiceState>,
    Json(req): Json<CreateStoreRequest>,
) -> Json<CreateStoreResponse> {
    match state.manager.create_store(&req.namespace, &req.store_name, req.partitions) {
        Ok(_) => Json(CreateStoreResponse {
            success: true,
            error: String::new(),
        }),
        Err(e) => Json(CreateStoreResponse {
            success: false,
            error: e.to_string(),
        }),
    }
}

async fn put(
    State(state): State<KvServiceState>,
    Json(req): Json<PutRequest>,
) -> Json<PutResponse> {
    let key = match STANDARD.decode(&req.key) {
        Ok(k) => k,
        Err(e) => {
            return Json(PutResponse {
                namespace: 0,
                partition: 0,
                offset: 0,
                error: format!("Invalid key encoding: {}", e),
            });
        }
    };

    let value = match STANDARD.decode(&req.value) {
        Ok(v) => v,
        Err(e) => {
            return Json(PutResponse {
                namespace: 0,
                partition: 0,
                offset: 0,
                error: format!("Invalid value encoding: {}", e),
            });
        }
    };

    match state.manager.put(&req.namespace, &req.store_name, req.partition, key, value) {
        Ok(token) => Json(PutResponse {
            namespace: token.namespace,
            partition: token.partition,
            offset: token.offset,
            error: String::new(),
        }),
        Err(e) => Json(PutResponse {
            namespace: 0,
            partition: 0,
            offset: 0,
            error: e.to_string(),
        }),
    }
}

async fn get(
    State(state): State<KvServiceState>,
    Json(req): Json<GetRequest>,
) -> Json<GetResponse> {
    let key = match STANDARD.decode(&req.key) {
        Ok(k) => k,
        Err(e) => {
            return Json(GetResponse {
                found: false,
                value: String::new(),
                version: 0,
                error: format!("Invalid key encoding: {}", e),
            });
        }
    };

    match state.manager.get(&req.namespace, &req.store_name, req.partition, &key, req.min_version) {
        Ok(Some(entry)) => Json(GetResponse {
            found: true,
            value: STANDARD.encode(entry.value.unwrap_or_default()),
            version: entry.version,
            error: String::new(),
        }),
        Ok(None) => Json(GetResponse {
            found: false,
            value: String::new(),
            version: 0,
            error: String::new(),
        }),
        Err(e) => Json(GetResponse {
            found: false,
            value: String::new(),
            version: 0,
            error: e.to_string(),
        }),
    }
}

async fn delete(
    State(state): State<KvServiceState>,
    Json(req): Json<DeleteRequest>,
) -> Json<DeleteResponse> {
    let key = match STANDARD.decode(&req.key) {
        Ok(k) => k,
        Err(e) => {
            return Json(DeleteResponse {
                namespace: 0,
                partition: 0,
                offset: 0,
                error: format!("Invalid key encoding: {}", e),
            });
        }
    };

    match state.manager.delete(&req.namespace, &req.store_name, req.partition, key) {
        Ok(token) => Json(DeleteResponse {
            namespace: token.namespace,
            partition: token.partition,
            offset: token.offset,
            error: String::new(),
        }),
        Err(e) => Json(DeleteResponse {
            namespace: 0,
            partition: 0,
            offset: 0,
            error: e.to_string(),
        }),
    }
}

async fn scan(
    State(state): State<KvServiceState>,
    Json(req): Json<ScanRequest>,
) -> Json<ScanResponse> {
    let start = match STANDARD.decode(&req.start) {
        Ok(s) => s,
        Err(e) => {
            return Json(ScanResponse {
                entries: Vec::new(),
                error: format!("Invalid start key encoding: {}", e),
            });
        }
    };

    let end = match STANDARD.decode(&req.end) {
        Ok(e) => e,
        Err(e) => {
            return Json(ScanResponse {
                entries: Vec::new(),
                error: format!("Invalid end key encoding: {}", e),
            });
        }
    };

    match state.manager.scan(&req.namespace, &req.store_name, req.partition, &start, &end, req.limit) {
        Ok(entries) => {
            let response_entries = entries
                .into_iter()
                .map(|entry| EntryResponse {
                    key: STANDARD.encode(&entry.key),
                    value: STANDARD.encode(entry.value.unwrap_or_default()),
                    version: entry.version,
                })
                .collect();

            Json(ScanResponse {
                entries: response_entries,
                error: String::new(),
            })
        }
        Err(e) => Json(ScanResponse {
            entries: Vec::new(),
            error: e.to_string(),
        }),
    }
}

pub fn router(state: KvServiceState) -> Router {
    Router::new()
        .route("/kv/create", post(create_store))
        .route("/kv/put", post(put))
        .route("/kv/get", post(get))
        .route("/kv/delete", post(delete))
        .route("/kv/scan", post(scan))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::LogManager;
    use tempfile::TempDir;

    #[test]
    fn test_kv_service() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(
            LogManager::new(temp_dir.path().join("logs"), 1024).unwrap()
        );
        let kv_manager = Arc::new(
            KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap()
        );
        let service = KvService::new(kv_manager);

        service.create_store("prod", "users", 1).unwrap();

        let token = service
            .put("prod", "users", 0, b"user:1".to_vec(), b"Alice".to_vec())
            .unwrap();
        
        assert_eq!(token.partition, 0);

        let entry = service.get("prod", "users", 0, b"user:1", None).unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"Alice");
    }
}

