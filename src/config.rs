use crate::error::{Error, Result};
use clap::Parser;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "r6e")]
#[command(about = "Ratosyne - Distributed data substrate", long_about = None)]
pub struct CliArgs {
    /// Node ID
    #[arg(long)]
    pub node_id: Option<String>,

    /// Server port
    #[arg(long, default_value = "6380")]
    pub port: u16,

    /// Coordinator addresses (comma-separated)
    #[arg(long)]
    pub coord: Option<String>,

    /// Config file path
    #[arg(long, default_value = "config.yaml")]
    pub config: PathBuf,

    /// Role to run (coord, log, all)
    #[arg(default_value = "all")]
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub server: ServerConfig,
    pub cluster: ClusterConfig,
    pub roles: Vec<String>,
    pub log: LogConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterConfig {
    pub node_id: String,
    pub coordinators: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    #[serde(default = "default_segment_size")]
    pub segment_size: u64,
    #[serde(default = "default_replication")]
    pub default_replication: u32,
    #[serde(default = "default_min_in_sync")]
    pub min_in_sync: u32,
    #[serde(default = "default_retention")]
    pub retention: RetentionConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionConfig {
    pub default: String, // e.g., "7d"
}

fn default_segment_size() -> u64 {
    100 * 1024 * 1024 // 100MB
}

fn default_replication() -> u32 {
    1
}

fn default_min_in_sync() -> u32 {
    1
}

fn default_retention() -> RetentionConfig {
    RetentionConfig {
        default: "7d".to_string(),
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 6380,
            },
            cluster: ClusterConfig {
                node_id: "node1".to_string(),
                coordinators: vec!["127.0.0.1:6380".to_string()],
            },
            roles: vec!["all".to_string()],
            log: LogConfig {
                segment_size: default_segment_size(),
                default_replication: default_replication(),
                min_in_sync: default_min_in_sync(),
                retention: default_retention(),
            },
        }
    }
}

impl Config {
    pub fn load(path: &PathBuf) -> Result<Self> {
        if !path.exists() {
            tracing::warn!("Config file not found, using defaults");
            return Ok(Config::default());
        }

        let contents = std::fs::read_to_string(path)?;
        let config: Config = serde_yaml::from_str(&contents)?;
        Ok(config)
    }

    pub fn merge_cli_args(mut self, args: &CliArgs) -> Self {
        if let Some(node_id) = &args.node_id {
            self.cluster.node_id = node_id.clone();
        }

        self.server.port = args.port;

        if let Some(coord) = &args.coord {
            self.cluster.coordinators = coord.split(',').map(|s| s.to_string()).collect();
        }

        if args.role != "all" {
            self.roles = vec![args.role.clone()];
        }

        self
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.roles.contains(&"all".to_string()) || self.roles.contains(&role.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.server.host, "0.0.0.0");
        assert_eq!(config.server.port, 6380);
        assert!(config.has_role("coord"));
        assert!(config.has_role("log"));
    }

    #[test]
    fn test_has_role() {
        let mut config = Config::default();
        config.roles = vec!["coord".to_string()];
        assert!(config.has_role("coord"));
        assert!(!config.has_role("log"));

        config.roles = vec!["all".to_string()];
        assert!(config.has_role("coord"));
        assert!(config.has_role("log"));
    }
}

