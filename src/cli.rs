use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

#[derive(Parser)]
#[command(name = "r6ectl")]
#[command(about = "Ratosyne CLI tool", long_about = None)]
struct Cli {
    /// Server address
    #[arg(long, default_value = "http://127.0.0.1:6380")]
    server: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Log operations
    Log {
        #[command(subcommand)]
        command: LogCommands,
    },
    /// Key-Value operations
    Kv {
        #[command(subcommand)]
        command: KvCommands,
    },
    /// Coordination operations
    Coord {
        #[command(subcommand)]
        command: CoordCommands,
    },
}

#[derive(Subcommand)]
enum LogCommands {
    /// Create a new log
    Create {
        namespace: String,
        log_name: String,
        #[arg(long, default_value = "1")]
        partitions: u32,
    },
    /// Write data to a log
    Write {
        namespace: String,
        log_name: String,
        partition: u32,
        data: String,
    },
    /// Read from a log
    Read {
        namespace: String,
        log_name: String,
        partition: u32,
        #[arg(long, default_value = "0")]
        offset: u64,
        #[arg(long, default_value = "10")]
        limit: u32,
    },
    /// Get end offset of a log
    EndOffset {
        namespace: String,
        log_name: String,
        partition: u32,
    },
}

#[derive(Subcommand)]
enum KvCommands {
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

#[derive(Subcommand)]
enum CoordCommands {
    /// Acquire a lease
    AcquireLease {
        name: String,
        #[arg(long, default_value = "30")]
        ttl: u64,
    },
    /// Renew a lease
    RenewLease { token: String },
    /// Release a lease
    ReleaseLease { token: String },
    /// Get a key
    Get { key: String },
    /// Put a key-value pair
    Put { key: String, value: String },
}

#[derive(Debug, Serialize)]
struct CreateLogRequest {
    namespace: String,
    log_name: String,
    partitions: u32,
}

#[derive(Debug, Deserialize)]
struct CreateLogResponse {
    success: bool,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct AppendRequest {
    namespace: String,
    log_name: String,
    partition: u32,
    data: String,
}

#[derive(Debug, Deserialize)]
struct AppendResponse {
    id: u64,
    timestamp: String,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct ReadRequest {
    namespace: String,
    log_name: String,
    partition: u32,
    offset: u64,
    limit: u32,
}

#[derive(Debug, Deserialize)]
struct ReadResponse {
    records: Vec<Record>,
    end_offset: u64,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Deserialize)]
struct Record {
    id: u64,
    data: String,
    timestamp: String,
}

#[derive(Debug, Serialize)]
struct AcquireLeaseRequest {
    name: String,
    ttl_seconds: u64,
}

#[derive(Debug, Deserialize)]
struct AcquireLeaseResponse {
    token: String,
    success: bool,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct RenewLeaseRequest {
    token: String,
}

#[derive(Debug, Deserialize)]
struct RenewLeaseResponse {
    success: bool,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct ReleaseLeaseRequest {
    token: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseLeaseResponse {
    success: bool,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Serialize)]
struct GetRequest {
    key: String,
}

#[derive(Debug, Deserialize)]
struct GetResponse {
    value: String,
    version: u64,
    found: bool,
}

#[derive(Debug, Serialize)]
struct PutRequest {
    key: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct PutResponse {
    version: u64,
}

// KV request/response structs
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Log { command } => handle_log_command(&cli.server, command).await?,
        Commands::Kv { command } => handle_kv_command(&cli.server, command).await?,
        Commands::Coord { command } => handle_coord_command(&cli.server, command).await?,
    }

    Ok(())
}

async fn handle_log_command(server: &str, command: LogCommands) -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();

    match command {
        LogCommands::Create {
            namespace,
            log_name,
            partitions,
        } => {
            let request = CreateLogRequest {
                namespace,
                log_name,
                partitions,
            };

            let response = client
                .post(format!("{}/log/create", server))
                .json(&request)
                .send()
                .await?
                .json::<CreateLogResponse>()
                .await?;

            if response.success {
                println!("Log created successfully");
            } else {
                println!("Error: {}", response.error);
            }
        }
        LogCommands::Write {
            namespace,
            log_name,
            partition,
            data,
        } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = AppendRequest {
                namespace,
                log_name,
                partition,
                data: STANDARD.encode(data.as_bytes()),
            };

            let response = client
                .post(format!("{}/log/append", server))
                .json(&request)
                .send()
                .await?
                .json::<AppendResponse>()
                .await?;

            if response.error.is_empty() {
                println!("Appended with ID: {} at {}", response.id, response.timestamp);
            } else {
                println!("Error: {}", response.error);
            }
        }
        LogCommands::Read {
            namespace,
            log_name,
            partition,
            offset,
            limit,
        } => {
            let request = ReadRequest {
                namespace,
                log_name,
                partition,
                offset,
                limit,
            };

            let response = client
                .post(format!("{}/log/read", server))
                .json(&request)
                .send()
                .await?
                .json::<ReadResponse>()
                .await?;

            if response.error.is_empty() {
                println!("Records (end_offset: {}):", response.end_offset);
                for record in response.records {
                    use base64::engine::general_purpose::STANDARD;
                    use base64::Engine;
                    
                    let data = STANDARD.decode(&record.data)?;
                    let data_str = String::from_utf8_lossy(&data);
                    println!("  [{}] {} - {}", record.id, record.timestamp, data_str);
                }
            } else {
                println!("Error: {}", response.error);
            }
        }
        LogCommands::EndOffset {
            namespace,
            log_name,
            partition,
        } => {
            let response = client
                .get(format!("{}/log/end_offset", server))
                .query(&[
                    ("namespace", namespace),
                    ("log_name", log_name),
                    ("partition", partition.to_string()),
                ])
                .send()
                .await?
                .json::<serde_json::Value>()
                .await?;

            if let Some(end_offset) = response.get("end_offset") {
                println!("End offset: {}", end_offset);
            } else if let Some(error) = response.get("error") {
                println!("Error: {}", error);
            }
        }
    }

    Ok(())
}

async fn handle_kv_command(server: &str, command: KvCommands) -> Result<(), Box<dyn std::error::Error>> {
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

async fn handle_coord_command(server: &str, command: CoordCommands) -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();

    match command {
        CoordCommands::AcquireLease { name, ttl } => {
            let request = AcquireLeaseRequest {
                name,
                ttl_seconds: ttl,
            };

            let response = client
                .post(format!("{}/coord/lease/acquire", server))
                .json(&request)
                .send()
                .await?
                .json::<AcquireLeaseResponse>()
                .await?;

            if response.success {
                println!("Lease acquired: {}", response.token);
            } else {
                println!("Error: {}", response.error);
            }
        }
        CoordCommands::RenewLease { token } => {
            let request = RenewLeaseRequest { token };

            let response = client
                .post(format!("{}/coord/lease/renew", server))
                .json(&request)
                .send()
                .await?
                .json::<RenewLeaseResponse>()
                .await?;

            if response.success {
                println!("Lease renewed successfully");
            } else {
                println!("Error: {}", response.error);
            }
        }
        CoordCommands::ReleaseLease { token } => {
            let request = ReleaseLeaseRequest { token };

            let response = client
                .post(format!("{}/coord/lease/release", server))
                .json(&request)
                .send()
                .await?
                .json::<ReleaseLeaseResponse>()
                .await?;

            if response.success {
                println!("Lease released successfully");
            } else {
                println!("Error: {}", response.error);
            }
        }
        CoordCommands::Get { key } => {
            let request = GetRequest { key };

            let response = client
                .post(format!("{}/coord/get", server))
                .json(&request)
                .send()
                .await?
                .json::<GetResponse>()
                .await?;

            if response.found {
                use base64::engine::general_purpose::STANDARD;
                use base64::Engine;
                
                let value_bytes = STANDARD.decode(&response.value)?;
                let value = String::from_utf8_lossy(&value_bytes);
                println!("Value: {} (version: {})", value, response.version);
            } else {
                println!("Key not found");
            }
        }
        CoordCommands::Put { key, value } => {
            use base64::engine::general_purpose::STANDARD;
            use base64::Engine;
            
            let request = PutRequest {
                key,
                value: STANDARD.encode(value.as_bytes()),
            };

            let response = client
                .post(format!("{}/coord/put", server))
                .json(&request)
                .send()
                .await?
                .json::<PutResponse>()
                .await?;

            println!("Stored with version: {}", response.version);
        }
    }

    Ok(())
}
