use clap::Subcommand;
use serde::{Deserialize, Serialize};

#[derive(Subcommand)]
pub enum KvCommands {
    /// Create a new KV store
    Create {
        namespace: String,
        store_name: String,
        #[arg(long, default_value = "1")]
        partitions: u32,
    },
    /// Put a key-value pair
    Put {
        namespace: String,
        store_name: String,
        partition: u32,
        key: String,
        value: String,
    },
    /// Get a value by key
    Get {
        namespace: String,
        store_name: String,
        partition: u32,
        key: String,
    },
    /// Delete a key
    Delete {
        namespace: String,
        store_name: String,
        partition: u32,
        key: String,
    },
    /// Scan a range of keys
    Scan {
        namespace: String,
        store_name: String,
        partition: u32,
        start: String,
        end: String,
        #[arg(long, default_value = "10")]
        limit: usize,
    },
}

#[derive(Debug, Serialize)]
struct CreateKvStoreRequest {
    namespace: String,
    store_name: String,
    partitions: u32,
}

#[derive(Debug, Deserialize)]
struct CreateKvStoreResponse {
    success: bool,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct KvPutRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct KvPutResponse {
    namespace: u64,
    partition: u32,
    offset: u64,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct KvGetRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
}

#[derive(Debug, Deserialize)]
struct KvGetResponse {
    found: bool,
    value: String,
    version: u64,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct KvDeleteRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    key: String,
}

#[derive(Debug, Deserialize)]
struct KvDeleteResponse {
    namespace: u64,
    partition: u32,
    offset: u64,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct KvScanRequest {
    namespace: String,
    store_name: String,
    partition: u32,
    start: String,
    end: String,
    limit: usize,
}

#[derive(Debug, Deserialize)]
struct KvScanResponse {
    entries: Vec<KvEntryResponse>,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Deserialize)]
struct KvEntryResponse {
    key: String,
    value: String,
    version: u64,
}

pub async fn handle_kv_command(server: &str, command: KvCommands) -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();

    match command {
        KvCommands::Create {
            namespace,
            store_name,
            partitions,
        } => {
            let request = CreateKvStoreRequest {
                namespace,
                store_name,
                partitions,
            };

            let response = client
                .post(format!("{}/kv/create", server))
                .json(&request)
                .send()
                .await?
                .json::<CreateKvStoreResponse>()
                .await?;

            if response.success {
                println!("KV store created successfully");
            } else {
                println!("Error: {}", response.error);
            }
        }
        KvCommands::Put {
            namespace,
            store_name,
            partition,
            key,
            value,
        } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = KvPutRequest {
                namespace,
                store_name,
                partition,
                key: STANDARD.encode(key.as_bytes()),
                value: STANDARD.encode(value.as_bytes()),
            };

            let response = client
                .post(format!("{}/kv/put", server))
                .json(&request)
                .send()
                .await?
                .json::<KvPutResponse>()
                .await?;

            if response.error.is_empty() {
                println!("Stored successfully (partition: {}, offset: {})", response.partition, response.offset);
            } else {
                println!("Error: {}", response.error);
            }
        }
        KvCommands::Get {
            namespace,
            store_name,
            partition,
            key,
        } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = KvGetRequest {
                namespace,
                store_name,
                partition,
                key: STANDARD.encode(key.as_bytes()),
            };

            let response = client
                .post(format!("{}/kv/get", server))
                .json(&request)
                .send()
                .await?
                .json::<KvGetResponse>()
                .await?;

            if response.found {
                let value_bytes = STANDARD.decode(&response.value)?;
                let value = String::from_utf8_lossy(&value_bytes);
                println!("Value: {} (version: {})", value, response.version);
            } else if !response.error.is_empty() {
                println!("Error: {}", response.error);
            } else {
                println!("Key not found");
            }
        }
        KvCommands::Delete {
            namespace,
            store_name,
            partition,
            key,
        } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = KvDeleteRequest {
                namespace,
                store_name,
                partition,
                key: STANDARD.encode(key.as_bytes()),
            };

            let response = client
                .post(format!("{}/kv/delete", server))
                .json(&request)
                .send()
                .await?
                .json::<KvDeleteResponse>()
                .await?;

            if response.error.is_empty() {
                println!("Deleted successfully (partition: {}, offset: {})", response.partition, response.offset);
            } else {
                println!("Error: {}", response.error);
            }
        }
        KvCommands::Scan {
            namespace,
            store_name,
            partition,
            start,
            end,
            limit,
        } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = KvScanRequest {
                namespace,
                store_name,
                partition,
                start: STANDARD.encode(start.as_bytes()),
                end: STANDARD.encode(end.as_bytes()),
                limit,
            };

            let response = client
                .post(format!("{}/kv/scan", server))
                .json(&request)
                .send()
                .await?
                .json::<KvScanResponse>()
                .await?;

            if response.error.is_empty() {
                println!("Found {} entries:", response.entries.len());
                for entry in response.entries {
                    let key_bytes = STANDARD.decode(&entry.key)?;
                    let key = String::from_utf8_lossy(&key_bytes);
                    let value_bytes = STANDARD.decode(&entry.value)?;
                    let value = String::from_utf8_lossy(&value_bytes);
                    println!("  {} = {} (version: {})", key, value, entry.version);
                }
            } else {
                println!("Error: {}", response.error);
            }
        }
    }

    Ok(())
}

