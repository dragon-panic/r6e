use crate::error::{Error, Result};
use crate::storage::record::Record;
use parking_lot::RwLock;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// A segment file containing log records
pub struct Segment {
    base_path: PathBuf,
    start_offset: u64,
    file: RwLock<File>,
    end_offset: RwLock<u64>,
    size: RwLock<u64>,
}

impl Segment {
    pub fn create(base_path: PathBuf, start_offset: u64) -> Result<Self> {
        std::fs::create_dir_all(&base_path)?;
        let file_path = Self::file_path(&base_path, start_offset);
        
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .open(&file_path)?;

        Ok(Segment {
            base_path,
            start_offset,
            file: RwLock::new(file),
            end_offset: RwLock::new(start_offset),
            size: RwLock::new(0),
        })
    }

    pub fn open(base_path: PathBuf, start_offset: u64) -> Result<Self> {
        let file_path = Self::file_path(&base_path, start_offset);
        
        let file = OpenOptions::new()
            .write(true)
            .read(true)
            .open(&file_path)?;

        let metadata = file.metadata()?;
        let size = metadata.len();

        let mut segment = Segment {
            base_path,
            start_offset,
            file: RwLock::new(file),
            end_offset: RwLock::new(start_offset),
            size: RwLock::new(size),
        };

        segment.scan_records()?;
        Ok(segment)
    }

    fn scan_records(&mut self) -> Result<()> {
        let mut file = self.file.write();
        file.seek(SeekFrom::Start(0))?;

        let mut offset = self.start_offset;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        let mut pos = 0;
        while pos < buffer.len() {
            match Record::decode(&buffer[pos..]) {
                Ok((record, record_size)) => {
                    offset = record.id + 1;
                    pos += record_size;
                }
                Err(_) => break,
            }
        }

        *self.end_offset.write() = offset;
        Ok(())
    }

    pub fn append(&self, id: u64, data: &[u8]) -> Result<()> {
        let record = Record::new(id, data.to_vec());
        let encoded = record.encode();

        let mut file = self.file.write();
        file.seek(SeekFrom::End(0))?;
        file.write_all(&encoded)?;
        file.sync_data()?;

        *self.end_offset.write() = id + 1;
        *self.size.write() += encoded.len() as u64;

        Ok(())
    }

    pub fn read_from(&self, offset: u64, limit: u32) -> Result<Vec<Record>> {
        if offset < self.start_offset {
            return Ok(Vec::new());
        }

        let mut file = self.file.write();
        file.seek(SeekFrom::Start(0))?;

        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        let mut records = Vec::new();
        let mut pos = 0;
        let mut current_offset = self.start_offset;

        while pos < buffer.len() && records.len() < limit as usize {
            match Record::decode(&buffer[pos..]) {
                Ok((record, record_size)) => {
                    if record.id >= offset {
                        records.push(record);
                    }
                    pos += record_size;
                    current_offset += 1;
                }
                Err(_) => break,
            }
        }

        Ok(records)
    }

    pub fn start_offset(&self) -> u64 {
        self.start_offset
    }

    pub fn end_offset(&self) -> u64 {
        *self.end_offset.read()
    }

    pub fn size(&self) -> u64 {
        *self.size.read()
    }

    fn file_path(base_path: &PathBuf, start_offset: u64) -> PathBuf {
        base_path.join(format!("{:020}.log", start_offset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_segment_create_and_append() {
        let temp_dir = TempDir::new().unwrap();
        let segment = Segment::create(temp_dir.path().to_path_buf(), 0).unwrap();

        segment.append(0, b"hello").unwrap();
        segment.append(1, b"world").unwrap();

        assert_eq!(segment.end_offset(), 2);
    }

    #[test]
    fn test_segment_read() {
        let temp_dir = TempDir::new().unwrap();
        let segment = Segment::create(temp_dir.path().to_path_buf(), 0).unwrap();

        segment.append(0, b"hello").unwrap();
        segment.append(1, b"world").unwrap();

        let records = segment.read_from(0, 10).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].data, b"hello");
        assert_eq!(records[1].data, b"world");

        let records = segment.read_from(1, 10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].data, b"world");
    }

    #[test]
    fn test_segment_reopen() {
        let temp_dir = TempDir::new().unwrap();
        
        {
            let segment = Segment::create(temp_dir.path().to_path_buf(), 0).unwrap();
            segment.append(0, b"hello").unwrap();
            segment.append(1, b"world").unwrap();
        }

        let segment = Segment::open(temp_dir.path().to_path_buf(), 0).unwrap();
        assert_eq!(segment.end_offset(), 2);

        let records = segment.read_from(0, 10).unwrap();
        assert_eq!(records.len(), 2);
    }
}

