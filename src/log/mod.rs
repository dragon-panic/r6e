pub mod service;
pub mod storage;
pub mod segment;
pub mod record;

use crate::error::{Error, Result};
use record::Record;
use storage::StorageManager;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Log manager that handles log operations
pub struct LogManager {
    storage: Arc<StorageManager>,
    metadata: RwLock<HashMap<String, LogMetadata>>,
}

#[derive(Debug, Clone)]
pub struct LogMetadata {
    pub namespace: String,
    pub log_name: String,
    pub partitions: u32,
}

impl LogManager {
    pub fn new(base_path: PathBuf, segment_size: u64) -> Result<Self> {
        let storage = Arc::new(StorageManager::new(base_path, segment_size)?);
        Ok(LogManager {
            storage,
            metadata: RwLock::new(HashMap::new()),
        })
    }

    pub fn create_log(&self, namespace: &str, log_name: &str, partitions: u32) -> Result<()> {
        let key = format!("{}/{}", namespace, log_name);
        let mut metadata = self.metadata.write();
        
        if metadata.contains_key(&key) {
            return Err(Error::Log(format!("Log already exists: {}", key)));
        }

        metadata.insert(
            key,
            LogMetadata {
                namespace: namespace.to_string(),
                log_name: log_name.to_string(),
                partitions,
            },
        );

        for partition in 0..partitions {
            self.storage.get_or_create_partition(namespace, log_name, partition)?;
        }

        Ok(())
    }

    pub fn append(&self, namespace: &str, log_name: &str, partition: u32, data: &[u8]) -> Result<u64> {
        let partition_storage = self
            .storage
            .get_or_create_partition(namespace, log_name, partition)?;
        
        partition_storage.append(data)
    }

    pub fn read(
        &self,
        namespace: &str,
        log_name: &str,
        partition: u32,
        offset: u64,
        limit: u32,
    ) -> Result<Vec<Record>> {
        let partition_storage = self
            .storage
            .get_or_create_partition(namespace, log_name, partition)?;
        
        partition_storage.read(offset, limit)
    }

    pub fn read_from(
        &self,
        namespace: &str,
        log_name: &str,
        partition: u32,
        min_id: u64,
        limit: u32,
    ) -> Result<Vec<Record>> {
        let partition_storage = self
            .storage
            .get_or_create_partition(namespace, log_name, partition)?;
        
        let end_offset = partition_storage.end_offset();
        if end_offset < min_id {
            return Ok(Vec::new());
        }

        partition_storage.read(min_id, limit)
    }

    pub fn get_end_offset(&self, namespace: &str, log_name: &str, partition: u32) -> Result<u64> {
        let partition_storage = self
            .storage
            .get_or_create_partition(namespace, log_name, partition)?;
        
        Ok(partition_storage.end_offset())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_log_manager_create_and_append() {
        let temp_dir = TempDir::new().unwrap();
        let manager = LogManager::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        manager.create_log("prod", "events", 2).unwrap();

        let id = manager.append("prod", "events", 0, b"hello").unwrap();
        assert_eq!(id, 0);

        let records = manager.read("prod", "events", 0, 0, 10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].data, b"hello");
    }

    #[test]
    fn test_log_manager_read_from() {
        let temp_dir = TempDir::new().unwrap();
        let manager = LogManager::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        manager.create_log("prod", "events", 1).unwrap();

        for i in 0..5 {
            let data = format!("message {}", i);
            manager.append("prod", "events", 0, data.as_bytes()).unwrap();
        }

        let records = manager.read_from("prod", "events", 0, 3, 10).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].id, 3);
        assert_eq!(records[1].id, 4);
    }

    #[test]
    fn test_log_manager_get_end_offset() {
        let temp_dir = TempDir::new().unwrap();
        let manager = LogManager::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        manager.create_log("prod", "events", 1).unwrap();

        let end_offset = manager.get_end_offset("prod", "events", 0).unwrap();
        assert_eq!(end_offset, 0);

        manager.append("prod", "events", 0, b"hello").unwrap();

        let end_offset = manager.get_end_offset("prod", "events", 0).unwrap();
        assert_eq!(end_offset, 1);
    }
}

