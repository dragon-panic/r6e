use clap::Subcommand;
use serde::{Deserialize, Serialize};

#[derive(Subcommand)]
pub enum LogCommands {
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

pub async fn handle_log_command(server: &str, command: LogCommands) -> Result<(), Box<dyn std::error::Error>> {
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

