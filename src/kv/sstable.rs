use crate::error::{Error, Result};
use crate::kv::KvEntry;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// SSTable (Sorted String Table) - Immutable on-disk storage for key-value pairs
/// Format:
/// [Entry1][Entry2]...[EntryN][Index][Footer]
///
/// Entry format:
/// [key_len: u32][key: bytes][value_len: u32][value: bytes][version: u64][deleted: u8]
///
/// Index format:
/// [num_entries: u32][key1: bytes][offset1: u64]...[keyN: bytes][offsetN: u64]
///
/// Footer format:
/// [index_offset: u64][num_entries: u32][magic: u32]
const SSTABLE_MAGIC: u32 = 0x53535442; // "SSTB"
const FOOTER_SIZE: usize = 16; // 8 + 4 + 4

#[derive(Debug, Clone)]
pub struct SSTable {
    path: PathBuf,
    id: u64,
    num_entries: u32,
    min_key: Vec<u8>,
    max_key: Vec<u8>,
}

impl SSTable {
    /// Create a new SSTable from a list of entries
    pub fn create(base_path: &Path, id: u64, entries: Vec<KvEntry>) -> Result<Self> {
        if entries.is_empty() {
            return Err(Error::Kv("Cannot create empty SSTable".to_string()));
        }

        let path = Self::sstable_path(base_path, id);
        std::fs::create_dir_all(base_path)?;

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)?;

        let mut index = BTreeMap::new();
        let mut offset = 0u64;

        // Write entries
        for entry in &entries {
            index.insert(entry.key.clone(), offset);
            
            let key_len = entry.key.len() as u32;
            file.write_all(&key_len.to_le_bytes())?;
            offset += 4;

            file.write_all(&entry.key)?;
            offset += key_len as u64;

            let empty_vec = Vec::new();
            let value = entry.value.as_ref().unwrap_or(&empty_vec);
            let value_len = value.len() as u32;
            file.write_all(&value_len.to_le_bytes())?;
            offset += 4;

            file.write_all(value)?;
            offset += value_len as u64;

            file.write_all(&entry.version.to_le_bytes())?;
            offset += 8;

            file.write_all(&[if entry.deleted { 1u8 } else { 0u8 }])?;
            offset += 1;
        }

        let index_offset = offset;

        // Write index
        let num_entries = entries.len() as u32;
        file.write_all(&num_entries.to_le_bytes())?;

        for (key, entry_offset) in &index {
            let key_len = key.len() as u32;
            file.write_all(&key_len.to_le_bytes())?;
            file.write_all(key)?;
            file.write_all(&entry_offset.to_le_bytes())?;
        }

        // Write footer
        file.write_all(&index_offset.to_le_bytes())?;
        file.write_all(&num_entries.to_le_bytes())?;
        file.write_all(&SSTABLE_MAGIC.to_le_bytes())?;

        file.sync_all()?;

        Ok(SSTable {
            path,
            id,
            num_entries,
            min_key: entries.first().unwrap().key.clone(),
            max_key: entries.last().unwrap().key.clone(),
        })
    }

    /// Open an existing SSTable
    pub fn open(base_path: &Path, id: u64) -> Result<Self> {
        let path = Self::sstable_path(base_path, id);
        
        let mut file = OpenOptions::new().read(true).open(&path)?;
        
        // Read footer
        file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        let mut footer = vec![0u8; FOOTER_SIZE];
        file.read_exact(&mut footer)?;

        let index_offset = u64::from_le_bytes(footer[0..8].try_into().unwrap());
        let num_entries = u32::from_le_bytes(footer[8..12].try_into().unwrap());
        let magic = u32::from_le_bytes(footer[12..16].try_into().unwrap());

        if magic != SSTABLE_MAGIC {
            return Err(Error::Storage("Invalid SSTable magic number".to_string()));
        }

        // Read index to get min/max keys
        file.seek(SeekFrom::Start(index_offset))?;
        let mut index_buffer = Vec::new();
        file.read_to_end(&mut index_buffer)?;

        // Remove footer from buffer
        let index_len = index_buffer.len() - FOOTER_SIZE;
        index_buffer.truncate(index_len);

        let mut pos = 4; // Skip num_entries
        let mut keys = Vec::new();

        for _ in 0..num_entries {
            if pos + 4 > index_buffer.len() {
                break;
            }
            let key_len = u32::from_le_bytes(index_buffer[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;

            if pos + key_len > index_buffer.len() {
                break;
            }
            let key = index_buffer[pos..pos + key_len].to_vec();
            keys.push(key);
            pos += key_len;
            pos += 8; // Skip offset
        }

        let min_key = keys.first().cloned().unwrap_or_default();
        let max_key = keys.last().cloned().unwrap_or_default();

        Ok(SSTable {
            path,
            id,
            num_entries,
            min_key,
            max_key,
        })
    }

    /// Get a value by key
    pub fn get(&self, key: &[u8]) -> Result<Option<KvEntry>> {
        // Check if key might be in range
        if key < self.min_key.as_slice() || key > self.max_key.as_slice() {
            return Ok(None);
        }

        let mut file = OpenOptions::new().read(true).open(&self.path)?;
        
        // Read footer
        file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        let mut footer = vec![0u8; FOOTER_SIZE];
        file.read_exact(&mut footer)?;
        let index_offset = u64::from_le_bytes(footer[0..8].try_into().unwrap());

        // Read index
        file.seek(SeekFrom::Start(index_offset))?;
        let mut index_buffer = Vec::new();
        file.read_to_end(&mut index_buffer)?;
        let index_len = index_buffer.len() - FOOTER_SIZE;
        index_buffer.truncate(index_len);

        // Find offset for key in index
        let mut pos = 4; // Skip num_entries
        let mut entry_offset: Option<u64> = None;

        for _ in 0..self.num_entries {
            if pos + 4 > index_buffer.len() {
                break;
            }
            let key_len = u32::from_le_bytes(index_buffer[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;

            if pos + key_len > index_buffer.len() {
                break;
            }
            let idx_key = &index_buffer[pos..pos + key_len];
            pos += key_len;

            if pos + 8 > index_buffer.len() {
                break;
            }
            let offset = u64::from_le_bytes(index_buffer[pos..pos + 8].try_into().unwrap());
            pos += 8;

            if idx_key == key {
                entry_offset = Some(offset);
                break;
            }
        }

        if let Some(offset) = entry_offset {
            // Read entry at offset
            file.seek(SeekFrom::Start(offset))?;
            self.read_entry(&mut file)
        } else {
            Ok(None)
        }
    }

    /// Scan entries in a range
    pub fn scan(&self, start: &[u8], end: &[u8], limit: usize) -> Result<Vec<KvEntry>> {
        let mut file = OpenOptions::new().read(true).open(&self.path)?;
        
        // Read footer
        file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        let mut footer = vec![0u8; FOOTER_SIZE];
        file.read_exact(&mut footer)?;
        let index_offset = u64::from_le_bytes(footer[0..8].try_into().unwrap());

        // Read all entries (for simplicity, can be optimized with index)
        file.seek(SeekFrom::Start(0))?;
        let mut results = Vec::new();

        while file.stream_position()? < index_offset && results.len() < limit {
            match self.read_entry(&mut file) {
                Ok(Some(entry)) => {
                    if entry.key >= start.to_vec() && entry.key < end.to_vec() {
                        results.push(entry);
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        Ok(results)
    }

    /// Read an entry from the file at the current position
    fn read_entry(&self, file: &mut File) -> Result<Option<KvEntry>> {
        let mut buf = [0u8; 4];
        
        if file.read_exact(&mut buf).is_err() {
            return Ok(None);
        }
        let key_len = u32::from_le_bytes(buf) as usize;

        let mut key = vec![0u8; key_len];
        file.read_exact(&mut key)?;

        file.read_exact(&mut buf)?;
        let value_len = u32::from_le_bytes(buf) as usize;

        let mut value = vec![0u8; value_len];
        file.read_exact(&mut value)?;

        let mut version_buf = [0u8; 8];
        file.read_exact(&mut version_buf)?;
        let version = u64::from_le_bytes(version_buf);

        let mut deleted_buf = [0u8; 1];
        file.read_exact(&mut deleted_buf)?;
        let deleted = deleted_buf[0] == 1;

        Ok(Some(KvEntry {
            key,
            value: if value.is_empty() { None } else { Some(value) },
            version,
            deleted,
        }))
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn num_entries(&self) -> u32 {
        self.num_entries
    }

    pub fn min_key(&self) -> &[u8] {
        &self.min_key
    }

    pub fn max_key(&self) -> &[u8] {
        &self.max_key
    }

    fn sstable_path(base_path: &Path, id: u64) -> PathBuf {
        base_path.join(format!("{:020}.sst", id))
    }
}

/// Manages multiple SSTables and handles compaction
pub struct SSTableManager {
    base_path: PathBuf,
    sstables: RwLock<Vec<SSTable>>,
    next_id: RwLock<u64>,
}

impl SSTableManager {
    pub fn new(base_path: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&base_path)?;
        
        let mut manager = SSTableManager {
            base_path: base_path.clone(),
            sstables: RwLock::new(Vec::new()),
            next_id: RwLock::new(0),
        };

        manager.load_sstables()?;
        Ok(manager)
    }

    fn load_sstables(&mut self) -> Result<()> {
        let entries = std::fs::read_dir(&self.base_path)?;
        let mut ids = Vec::new();

        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if let Some(ext) = path.extension() {
                if ext == "sst" {
                    if let Some(name) = path.file_stem() {
                        if let Ok(id) = name.to_string_lossy().parse::<u64>() {
                            ids.push(id);
                        }
                    }
                }
            }
        }

        ids.sort();

        let mut sstables = Vec::new();
        for id in &ids {
            let sstable = SSTable::open(&self.base_path, *id)?;
            sstables.push(sstable);
        }

        *self.next_id.write() = ids.last().map(|id| id + 1).unwrap_or(0);
        *self.sstables.write() = sstables;

        Ok(())
    }

    pub fn create_sstable(&self, entries: Vec<KvEntry>) -> Result<SSTable> {
        let id = {
            let mut next_id = self.next_id.write();
            let id = *next_id;
            *next_id += 1;
            id
        };

        let sstable = SSTable::create(&self.base_path, id, entries)?;
        
        let mut sstables = self.sstables.write();
        sstables.push(sstable.clone());

        Ok(sstable)
    }

    pub fn get(&self, key: &[u8]) -> Result<Option<KvEntry>> {
        let sstables = self.sstables.read();
        
        // Search from newest to oldest
        for sstable in sstables.iter().rev() {
            if let Some(entry) = sstable.get(key)? {
                return Ok(Some(entry));
            }
        }

        Ok(None)
    }

    pub fn scan(&self, start: &[u8], end: &[u8], limit: usize) -> Result<Vec<KvEntry>> {
        let sstables = self.sstables.read();
        let mut all_entries = BTreeMap::new();

        // Collect all entries from all SSTables
        for sstable in sstables.iter() {
            let entries = sstable.scan(start, end, limit)?;
            for entry in entries {
                // Keep the latest version
                all_entries
                    .entry(entry.key.clone())
                    .and_modify(|e: &mut KvEntry| {
                        if entry.version > e.version {
                            *e = entry.clone();
                        }
                    })
                    .or_insert(entry);
            }
        }

        Ok(all_entries.into_values().take(limit).collect())
    }

    pub fn sstable_count(&self) -> usize {
        self.sstables.read().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_sstable_create_and_open() {
        let temp_dir = TempDir::new().unwrap();
        
        let entries = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value1".to_vec()),
                version: 1,
                deleted: false,
            },
            KvEntry {
                key: b"key2".to_vec(),
                value: Some(b"value2".to_vec()),
                version: 2,
                deleted: false,
            },
        ];

        let sstable = SSTable::create(temp_dir.path(), 0, entries).unwrap();
        assert_eq!(sstable.num_entries(), 2);

        let reopened = SSTable::open(temp_dir.path(), 0).unwrap();
        assert_eq!(reopened.num_entries(), 2);
    }

    #[test]
    fn test_sstable_get() {
        let temp_dir = TempDir::new().unwrap();
        
        let entries = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value1".to_vec()),
                version: 1,
                deleted: false,
            },
            KvEntry {
                key: b"key2".to_vec(),
                value: Some(b"value2".to_vec()),
                version: 2,
                deleted: false,
            },
        ];

        let sstable = SSTable::create(temp_dir.path(), 0, entries).unwrap();
        
        let entry = sstable.get(b"key1").unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"value1");
        
        let entry = sstable.get(b"key2").unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"value2");
        
        let entry = sstable.get(b"key3").unwrap();
        assert!(entry.is_none());
    }

    #[test]
    fn test_sstable_scan() {
        let temp_dir = TempDir::new().unwrap();
        
        let entries = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value1".to_vec()),
                version: 1,
                deleted: false,
            },
            KvEntry {
                key: b"key2".to_vec(),
                value: Some(b"value2".to_vec()),
                version: 2,
                deleted: false,
            },
            KvEntry {
                key: b"key3".to_vec(),
                value: Some(b"value3".to_vec()),
                version: 3,
                deleted: false,
            },
        ];

        let sstable = SSTable::create(temp_dir.path(), 0, entries).unwrap();
        
        let results = sstable.scan(b"key1", b"key3", 10).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].key, b"key1");
        assert_eq!(results[1].key, b"key2");
    }

    #[test]
    fn test_sstable_manager() {
        let temp_dir = TempDir::new().unwrap();
        let manager = SSTableManager::new(temp_dir.path().to_path_buf()).unwrap();

        let entries1 = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value1".to_vec()),
                version: 1,
                deleted: false,
            },
        ];

        manager.create_sstable(entries1).unwrap();
        assert_eq!(manager.sstable_count(), 1);

        let entry = manager.get(b"key1").unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"value1");
    }

    #[test]
    fn test_sstable_manager_multiple_versions() {
        let temp_dir = TempDir::new().unwrap();
        let manager = SSTableManager::new(temp_dir.path().to_path_buf()).unwrap();

        // Create first SSTable with version 1
        let entries1 = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value1".to_vec()),
                version: 1,
                deleted: false,
            },
        ];
        manager.create_sstable(entries1).unwrap();

        // Create second SSTable with version 2
        let entries2 = vec![
            KvEntry {
                key: b"key1".to_vec(),
                value: Some(b"value2".to_vec()),
                version: 2,
                deleted: false,
            },
        ];
        manager.create_sstable(entries2).unwrap();

        // Should get the latest version
        let entry = manager.get(b"key1").unwrap().unwrap();
        assert_eq!(entry.value.unwrap(), b"value2");
        assert_eq!(entry.version, 2);
    }
}

