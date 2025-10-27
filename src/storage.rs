pub mod record;
pub mod segment;

use crate::error::{Error, Result};
use parking_lot::RwLock;
use segment::Segment;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Manages storage for a single log partition
pub struct PartitionStorage {
    base_path: PathBuf,
    segments: RwLock<Vec<Arc<Segment>>>,
    segment_size: u64,
    current_offset: RwLock<u64>,
}

impl PartitionStorage {
    pub fn new(base_path: PathBuf, segment_size: u64) -> Result<Self> {
        std::fs::create_dir_all(&base_path)?;
        
        let mut storage = PartitionStorage {
            base_path,
            segments: RwLock::new(Vec::new()),
            segment_size,
            current_offset: RwLock::new(0),
        };

        storage.load_segments()?;
        Ok(storage)
    }

    fn load_segments(&mut self) -> Result<()> {
        let mut segments = Vec::new();
        let entries = std::fs::read_dir(&self.base_path)?;

        let mut segment_starts = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if let Some(ext) = path.extension() {
                if ext == "log" {
                    if let Some(name) = path.file_stem() {
                        if let Ok(start_offset) = name.to_string_lossy().parse::<u64>() {
                            segment_starts.push(start_offset);
                        }
                    }
                }
            }
        }

        segment_starts.sort();

        for start_offset in segment_starts {
            let segment = Segment::open(self.base_path.clone(), start_offset)?;
            segments.push(Arc::new(segment));
        }

        if segments.is_empty() {
            let segment = Segment::create(self.base_path.clone(), 0)?;
            segments.push(Arc::new(segment));
        }

        let last_offset = segments
            .last()
            .map(|s| s.end_offset())
            .unwrap_or(0);
        *self.current_offset.write() = last_offset;

        *self.segments.write() = segments;
        Ok(())
    }

    pub fn append(&self, data: &[u8]) -> Result<u64> {
        let mut current_offset = self.current_offset.write();
        let id = *current_offset;
        *current_offset += 1;

        let segments = self.segments.read();
        let last_segment = segments
            .last()
            .ok_or_else(|| Error::Storage("No segments available".to_string()))?;

        if last_segment.size() >= self.segment_size {
            drop(segments);
            self.roll_segment(id)?;
            let segments = self.segments.read();
            let last_segment = segments
                .last()
                .ok_or_else(|| Error::Storage("No segments after roll".to_string()))?;
            last_segment.append(id, data)?;
        } else {
            last_segment.append(id, data)?;
        }

        Ok(id)
    }

    pub fn read(&self, offset: u64, limit: u32) -> Result<Vec<record::Record>> {
        let segments = self.segments.read();
        let mut records = Vec::new();
        let mut count = 0;

        for segment in segments.iter() {
            if segment.start_offset() <= offset && offset < segment.end_offset() {
                let segment_records = segment.read_from(offset, limit - count)?;
                count += segment_records.len() as u32;
                records.extend(segment_records);

                if count >= limit {
                    break;
                }
            } else if segment.start_offset() > offset {
                let segment_records = segment.read_from(segment.start_offset(), limit - count)?;
                count += segment_records.len() as u32;
                records.extend(segment_records);

                if count >= limit {
                    break;
                }
            }
        }

        Ok(records)
    }

    pub fn end_offset(&self) -> u64 {
        *self.current_offset.read()
    }

    fn roll_segment(&self, start_offset: u64) -> Result<()> {
        let new_segment = Segment::create(self.base_path.clone(), start_offset)?;
        let mut segments = self.segments.write();
        segments.push(Arc::new(new_segment));
        Ok(())
    }
}

/// Manages storage for all logs across namespaces
pub struct StorageManager {
    base_path: PathBuf,
    partitions: RwLock<HashMap<String, Arc<PartitionStorage>>>,
    segment_size: u64,
}

impl StorageManager {
    pub fn new(base_path: PathBuf, segment_size: u64) -> Result<Self> {
        std::fs::create_dir_all(&base_path)?;
        Ok(StorageManager {
            base_path,
            partitions: RwLock::new(HashMap::new()),
            segment_size,
        })
    }

    pub fn get_or_create_partition(
        &self,
        namespace: &str,
        log_name: &str,
        partition: u32,
    ) -> Result<Arc<PartitionStorage>> {
        let key = format!("{}/{}/{}", namespace, log_name, partition);
        
        {
            let partitions = self.partitions.read();
            if let Some(partition) = partitions.get(&key) {
                return Ok(partition.clone());
            }
        }

        let partition_path = self
            .base_path
            .join("logs")
            .join(namespace)
            .join(log_name)
            .join(partition.to_string());

        let partition_storage = Arc::new(PartitionStorage::new(partition_path, self.segment_size)?);
        
        let mut partitions = self.partitions.write();
        partitions.insert(key.clone(), partition_storage.clone());
        
        Ok(partition_storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_partition_storage_append_and_read() {
        let temp_dir = TempDir::new().unwrap();
        let storage = PartitionStorage::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        let data = b"hello world";
        let id = storage.append(data).unwrap();
        assert_eq!(id, 0);

        let records = storage.read(0, 10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, 0);
        assert_eq!(records[0].data, data);
    }

    #[test]
    fn test_partition_storage_multiple_appends() {
        let temp_dir = TempDir::new().unwrap();
        let storage = PartitionStorage::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        for i in 0..10 {
            let data = format!("message {}", i);
            let id = storage.append(data.as_bytes()).unwrap();
            assert_eq!(id, i);
        }

        let records = storage.read(0, 10).unwrap();
        assert_eq!(records.len(), 10);

        let records = storage.read(5, 3).unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].id, 5);
    }

    #[test]
    fn test_storage_manager() {
        let temp_dir = TempDir::new().unwrap();
        let manager = StorageManager::new(temp_dir.path().to_path_buf(), 1024).unwrap();

        let partition1 = manager.get_or_create_partition("prod", "events", 0).unwrap();
        let partition2 = manager.get_or_create_partition("prod", "events", 0).unwrap();

        assert!(Arc::ptr_eq(&partition1, &partition2));
    }
}

