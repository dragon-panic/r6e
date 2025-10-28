use clap::Subcommand;
use serde::{Deserialize, Serialize};

#[derive(Subcommand)]
pub enum CoordCommands {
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

pub async fn handle_coord_command(server: &str, command: CoordCommands) -> Result<(), Box<dyn std::error::Error>> {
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

