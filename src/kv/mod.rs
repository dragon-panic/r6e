pub mod service;
pub mod sstable;

use crate::error::{Error, Result};
use crate::log::LogManager;
use parking_lot::RwLock;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use sstable::SSTableManager;

/// Consistency token for read-your-writes guarantees
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsistencyToken {
    pub namespace: u64, // hash of namespace
    pub partition: u32,
    pub offset: u64,
}

/// A key-value entry with versioning
#[derive(Debug, Clone)]
pub struct KvEntry {
    pub key: Vec<u8>,
    pub value: Option<Vec<u8>>, // None for tombstone
    pub version: u64,
    pub deleted: bool,
}

/// In-memory memtable backed by BTreeMap for sorted iteration
pub struct MemTable {
    entries: RwLock<BTreeMap<Vec<u8>, KvEntry>>,
    size: RwLock<usize>,
}

impl MemTable {
    pub fn new() -> Self {
        MemTable {
            entries: RwLock::new(BTreeMap::new()),
            size: RwLock::new(0),
        }
    }

    pub fn put(&self, key: Vec<u8>, value: Vec<u8>, version: u64) {
        let value_size = key.len() + value.len();
        let entry = KvEntry {
            key: key.clone(),
            value: Some(value),
            version,
            deleted: false,
        };
        
        let mut entries = self.entries.write();
        entries.insert(key, entry);
        *self.size.write() += value_size;
    }

    pub fn delete(&self, key: Vec<u8>, version: u64) {
        let entry = KvEntry {
            key: key.clone(),
            value: None,
            version,
            deleted: true,
        };
        
        let mut entries = self.entries.write();
        entries.insert(key.clone(), entry);
        *self.size.write() += key.len();
    }

    pub fn get(&self, key: &[u8]) -> Option<KvEntry> {
        let entries = self.entries.read();
        entries.get(key).cloned()
    }

    pub fn scan(&self, start: &[u8], end: &[u8], limit: usize) -> Vec<KvEntry> {
        let entries = self.entries.read();
        entries
            .range(start.to_vec()..end.to_vec())
            .take(limit)
            .map(|(_, entry)| entry.clone())
            .collect()
    }

    pub fn size(&self) -> usize {
        *self.size.read()
    }

    pub fn iter(&self) -> Vec<KvEntry> {
        let entries = self.entries.read();
        entries.values().cloned().collect()
    }

    pub fn clear(&self) {
        let mut entries = self.entries.write();
        entries.clear();
        *self.size.write() = 0;
    }
}

/// Metadata about a KV store
#[derive(Debug, Clone)]
pub struct KvStoreMetadata {
    pub namespace: String,
    pub store_name: String,
    pub partitions: u32,
}

/// KV Manager that coordinates memtable, SSTables, and WAL
pub struct KvManager {
    log_manager: Arc<LogManager>,
    memtables: RwLock<HashMap<String, Arc<MemTable>>>,
    sstable_managers: RwLock<HashMap<String, Arc<SSTableManager>>>,
    metadata: RwLock<HashMap<String, KvStoreMetadata>>,
    base_path: PathBuf,
    memtable_size_threshold: usize,
    compaction_threshold: usize,
}

impl KvManager {
    pub fn new(log_manager: Arc<LogManager>, base_path: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&base_path)?;
        Ok(KvManager {
            log_manager,
            memtables: RwLock::new(HashMap::new()),
            sstable_managers: RwLock::new(HashMap::new()),
            metadata: RwLock::new(HashMap::new()),
            base_path,
            memtable_size_threshold: 4 * 1024 * 1024, // 4MB default
            compaction_threshold: 10, // Trigger compaction after 10 SSTables
        })
    }

    pub fn create_store(&self, namespace: &str, store_name: &str, partitions: u32) -> Result<()> {
        let key = format!("{}/{}", namespace, store_name);
        let mut metadata = self.metadata.write();
        
        if metadata.contains_key(&key) {
            return Err(Error::Kv(format!("KV store already exists: {}", key)));
        }

        metadata.insert(
            key.clone(),
            KvStoreMetadata {
                namespace: namespace.to_string(),
                store_name: store_name.to_string(),
                partitions,
            },
        );

        // Create log for WAL
        let log_name = format!("kv-{}", store_name);
        self.log_manager.create_log(namespace, &log_name, partitions)?;

        // Create memtable for each partition
        let mut memtables = self.memtables.write();
        for partition in 0..partitions {
            let memtable_key = format!("{}/{}/{}", namespace, store_name, partition);
            memtables.insert(memtable_key, Arc::new(MemTable::new()));
        }

        Ok(())
    }

    pub fn put(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: Vec<u8>,
        value: Vec<u8>,
    ) -> Result<ConsistencyToken> {
        // Encode operation as log entry
        let operation = KvOperation::Put {
            key: key.clone(),
            value: value.clone(),
        };
        let encoded = operation.encode();

        // Write to WAL (log)
        let log_name = format!("kv-{}", store_name);
        let offset = self.log_manager.append(namespace, &log_name, partition, &encoded)?;

        // Apply to memtable
        let memtable = self.get_or_create_memtable(namespace, store_name, partition)?;
        memtable.put(key, value, offset);

        // Check if memtable needs flushing
        if memtable.size() >= self.memtable_size_threshold {
            self.flush_memtable(namespace, store_name, partition)?;
        }

        Ok(ConsistencyToken {
            namespace: Self::hash_namespace(namespace),
            partition,
            offset,
        })
    }

    pub fn get(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: &[u8],
        min_version: Option<u64>,
    ) -> Result<Option<KvEntry>> {
        let memtable = self.get_or_create_memtable(namespace, store_name, partition)?;
        
        if let Some(entry) = memtable.get(key) {
            if let Some(min_v) = min_version {
                if entry.version < min_v {
                    // TODO: Wait for version or read from log
                    return Ok(None);
                }
            }
            
            if entry.deleted {
                return Ok(None);
            }
            
            return Ok(Some(entry));
        }

        // Check SSTables if not in memtable
        let sstable_manager = self.get_or_create_sstable_manager(namespace, store_name, partition)?;
        if let Some(entry) = sstable_manager.get(key)? {
            if let Some(min_v) = min_version {
                if entry.version < min_v {
                    return Ok(None);
                }
            }
            
            if entry.deleted {
                return Ok(None);
            }
            
            return Ok(Some(entry));
        }

        Ok(None)
    }

    pub fn delete(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        key: Vec<u8>,
    ) -> Result<ConsistencyToken> {
        // Encode operation as log entry
        let operation = KvOperation::Delete {
            key: key.clone(),
        };
        let encoded = operation.encode();

        // Write to WAL (log)
        let log_name = format!("kv-{}", store_name);
        let offset = self.log_manager.append(namespace, &log_name, partition, &encoded)?;

        // Apply to memtable
        let memtable = self.get_or_create_memtable(namespace, store_name, partition)?;
        memtable.delete(key, offset);

        Ok(ConsistencyToken {
            namespace: Self::hash_namespace(namespace),
            partition,
            offset,
        })
    }

    pub fn scan(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
        start: &[u8],
        end: &[u8],
        limit: usize,
    ) -> Result<Vec<KvEntry>> {
        let memtable = self.get_or_create_memtable(namespace, store_name, partition)?;
        let sstable_manager = self.get_or_create_sstable_manager(namespace, store_name, partition)?;
        
        // Merge results from memtable and SSTables
        let mut all_entries = BTreeMap::new();
        
        // Add entries from SSTables
        let sstable_entries = sstable_manager.scan(start, end, limit)?;
        for entry in sstable_entries {
            all_entries.insert(entry.key.clone(), entry);
        }
        
        // Add entries from memtable (overriding older SSTable entries)
        let memtable_entries = memtable.scan(start, end, limit);
        for entry in memtable_entries {
            all_entries.insert(entry.key.clone(), entry);
        }
        
        // Filter out deleted entries and apply limit
        Ok(all_entries
            .into_values()
            .filter(|e| !e.deleted)
            .take(limit)
            .collect())
    }

    fn get_or_create_memtable(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
    ) -> Result<Arc<MemTable>> {
        let key = format!("{}/{}/{}", namespace, store_name, partition);
        
        {
            let memtables = self.memtables.read();
            if let Some(memtable) = memtables.get(&key) {
                return Ok(memtable.clone());
            }
        }

        let memtable = Arc::new(MemTable::new());
        
        let mut memtables = self.memtables.write();
        memtables.insert(key.clone(), memtable.clone());
        
        Ok(memtable)
    }

    fn get_or_create_sstable_manager(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
    ) -> Result<Arc<SSTableManager>> {
        let key = format!("{}/{}/{}", namespace, store_name, partition);
        
        {
            let managers = self.sstable_managers.read();
            if let Some(manager) = managers.get(&key) {
                return Ok(manager.clone());
            }
        }

        let sstable_path = self
            .base_path
            .join(namespace)
            .join(store_name)
            .join(partition.to_string());
        
        let manager = Arc::new(SSTableManager::new(sstable_path)?);
        
        let mut managers = self.sstable_managers.write();
        managers.insert(key.clone(), manager.clone());
        
        Ok(manager)
    }

    /// Flush memtable to SSTable
    fn flush_memtable(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
    ) -> Result<()> {
        let memtable = self.get_or_create_memtable(namespace, store_name, partition)?;
        let sstable_manager = self.get_or_create_sstable_manager(namespace, store_name, partition)?;
        
        // Get all entries from memtable
        let entries = memtable.iter();
        if entries.is_empty() {
            return Ok(());
        }
        
        // Create new SSTable
        sstable_manager.create_sstable(entries)?;
        
        // Clear memtable
        memtable.clear();
        
        // Check if compaction is needed
        if sstable_manager.sstable_count() >= self.compaction_threshold {
            self.compact_sstables(namespace, store_name, partition)?;
        }
        
        Ok(())
    }

    /// Compact SSTables by merging them
    pub fn compact_sstables(
        &self,
        namespace: &str,
        store_name: &str,
        partition: u32,
    ) -> Result<()> {
        let sstable_manager = self.get_or_create_sstable_manager(namespace, store_name, partition)?;
        
        // For now, just do a simple compaction by reading all entries
        // and creating a new SSTable with deduplicated entries
        // In a production system, this would be more sophisticated
        
        // Get all unique keys by scanning the entire range
        let all_entries = sstable_manager.scan(&[], &[0xff; 256], usize::MAX)?;
        
        if !all_entries.is_empty() {
            // Create a new compacted SSTable
            // This is a simplified version - in production, you'd remove old SSTables
            sstable_manager.create_sstable(all_entries)?;
        }
        
        Ok(())
    }

    fn hash_namespace(namespace: &str) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        namespace.hash(&mut hasher);
        hasher.finish()
    }
}

/// KV operations that get written to the log
#[derive(Debug, Clone)]
pub enum KvOperation {
    Put { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
}

impl KvOperation {
    pub fn encode(&self) -> Vec<u8> {
        // Simple encoding: [op_type: u8][key_len: u32][key][value_len: u32][value]
        match self {
            KvOperation::Put { key, value } => {
                let mut buffer = Vec::new();
                buffer.push(0u8); // Put operation
                buffer.extend_from_slice(&(key.len() as u32).to_le_bytes());
                buffer.extend_from_slice(key);
                buffer.extend_from_slice(&(value.len() as u32).to_le_bytes());
                buffer.extend_from_slice(value);
                buffer
            }
            KvOperation::Delete { key } => {
                let mut buffer = Vec::new();
                buffer.push(1u8); // Delete operation
                buffer.extend_from_slice(&(key.len() as u32).to_le_bytes());
                buffer.extend_from_slice(key);
                buffer
            }
        }
    }

    pub fn decode(buffer: &[u8]) -> Result<Self> {
        if buffer.is_empty() {
            return Err(Error::Kv("Empty buffer".to_string()));
        }

        let op_type = buffer[0];
        let mut pos = 1;

        if buffer.len() < pos + 4 {
            return Err(Error::Kv("Buffer too small for key length".to_string()));
        }

        let key_len = u32::from_le_bytes(buffer[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;

        if buffer.len() < pos + key_len {
            return Err(Error::Kv("Buffer too small for key".to_string()));
        }

        let key = buffer[pos..pos + key_len].to_vec();
        pos += key_len;

        match op_type {
            0 => {
                // Put
                if buffer.len() < pos + 4 {
                    return Err(Error::Kv("Buffer too small for value length".to_string()));
                }

                let value_len = u32::from_le_bytes(buffer[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;

                if buffer.len() < pos + value_len {
                    return Err(Error::Kv("Buffer too small for value".to_string()));
                }

                let value = buffer[pos..pos + value_len].to_vec();
                
                Ok(KvOperation::Put { key, value })
            }
            1 => {
                // Delete
                Ok(KvOperation::Delete { key })
            }
            _ => Err(Error::Kv(format!("Unknown operation type: {}", op_type))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_memtable_put_get() {
        let memtable = MemTable::new();
        memtable.put(b"key1".to_vec(), b"value1".to_vec(), 1);

        let entry = memtable.get(b"key1").unwrap();
        assert_eq!(entry.value.unwrap(), b"value1");
        assert_eq!(entry.version, 1);
    }

    #[test]
    fn test_memtable_delete() {
        let memtable = MemTable::new();
        memtable.put(b"key1".to_vec(), b"value1".to_vec(), 1);
        memtable.delete(b"key1".to_vec(), 2);

        let entry = memtable.get(b"key1").unwrap();
        assert!(entry.deleted);
        assert_eq!(entry.version, 2);
    }

    #[test]
    fn test_memtable_scan() {
        let memtable = MemTable::new();
        memtable.put(b"key1".to_vec(), b"value1".to_vec(), 1);
        memtable.put(b"key2".to_vec(), b"value2".to_vec(), 2);
        memtable.put(b"key3".to_vec(), b"value3".to_vec(), 3);

        let entries = memtable.scan(b"key1", b"key3", 10);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].key, b"key1");
        assert_eq!(entries[1].key, b"key2");
    }

    #[test]
    fn test_kv_operation_encode_decode() {
        let op = KvOperation::Put {
            key: b"test_key".to_vec(),
            value: b"test_value".to_vec(),
        };

        let encoded = op.encode();
        let decoded = KvOperation::decode(&encoded).unwrap();

        match decoded {
            KvOperation::Put { key, value } => {
                assert_eq!(key, b"test_key");
                assert_eq!(value, b"test_value");
            }
            _ => panic!("Expected Put operation"),
        }
    }

    #[test]
    fn test_kv_operation_delete_encode_decode() {
        let op = KvOperation::Delete {
            key: b"test_key".to_vec(),
        };

        let encoded = op.encode();
        let decoded = KvOperation::decode(&encoded).unwrap();

        match decoded {
            KvOperation::Delete { key } => {
                assert_eq!(key, b"test_key");
            }
            _ => panic!("Expected Delete operation"),
        }
    }

    #[test]
    fn test_kv_manager_create_store() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(LogManager::new(temp_dir.path().join("logs"), 1024).unwrap());
        let kv_manager = KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap();

        kv_manager.create_store("test", "users", 1).unwrap();
        
        // Should fail if store already exists
        let result = kv_manager.create_store("test", "users", 1);
        assert!(result.is_err());
    }

    #[test]
    fn test_kv_manager_put_get() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(LogManager::new(temp_dir.path().join("logs"), 1024).unwrap());
        let kv_manager = KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap();

        kv_manager.create_store("test", "users", 1).unwrap();

        let token = kv_manager
            .put("test", "users", 0, b"user:1".to_vec(), b"Alice".to_vec())
            .unwrap();
        
        assert_eq!(token.partition, 0);
        assert_eq!(token.offset, 0);

        let entry = kv_manager.get("test", "users", 0, b"user:1", None).unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"Alice");
    }

    #[test]
    fn test_kv_manager_delete() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(LogManager::new(temp_dir.path().join("logs"), 1024).unwrap());
        let kv_manager = KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap();

        kv_manager.create_store("test", "users", 1).unwrap();

        kv_manager
            .put("test", "users", 0, b"user:1".to_vec(), b"Alice".to_vec())
            .unwrap();
        
        kv_manager.delete("test", "users", 0, b"user:1".to_vec()).unwrap();

        let entry = kv_manager.get("test", "users", 0, b"user:1", None).unwrap();
        assert!(entry.is_none());
    }

    #[test]
    fn test_kv_manager_scan() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(LogManager::new(temp_dir.path().join("logs"), 1024).unwrap());
        let kv_manager = KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap();

        kv_manager.create_store("test", "users", 1).unwrap();

        kv_manager.put("test", "users", 0, b"user:1".to_vec(), b"Alice".to_vec()).unwrap();
        kv_manager.put("test", "users", 0, b"user:2".to_vec(), b"Bob".to_vec()).unwrap();
        kv_manager.put("test", "users", 0, b"user:3".to_vec(), b"Charlie".to_vec()).unwrap();

        let entries = kv_manager.scan("test", "users", 0, b"user:1", b"user:3", 10).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].key, b"user:1");
        assert_eq!(entries[1].key, b"user:2");
    }

    #[test]
    fn test_consistency_token() {
        let temp_dir = TempDir::new().unwrap();
        let log_manager = Arc::new(LogManager::new(temp_dir.path().join("logs"), 1024).unwrap());
        let kv_manager = KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap();

        kv_manager.create_store("test", "users", 1).unwrap();

        let token1 = kv_manager
            .put("test", "users", 0, b"user:1".to_vec(), b"Alice".to_vec())
            .unwrap();
        
        let token2 = kv_manager
            .put("test", "users", 0, b"user:2".to_vec(), b"Bob".to_vec())
            .unwrap();

        assert_eq!(token1.partition, 0);
        assert_eq!(token2.partition, 0);
        assert!(token2.offset > token1.offset);
    }
}

