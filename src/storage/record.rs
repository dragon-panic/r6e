use crate::error::{Error, Result};
use chrono::{DateTime, Utc};
use crc32fast::Hasher;
use std::io::{Read, Write};

/// Record format:
/// ┌────────────┬──────────┬──────────┬─────────┬──────────┐
/// │ ID (u64)   │ CRC (u32)│ Len (u32)│ Data    │ Padding  │
/// │ 8 bytes    │ 4 bytes  │ 4 bytes  │ N bytes │ align 8  │
/// └────────────┴──────────┴──────────┴─────────┴──────────┘
pub const RECORD_HEADER_SIZE: usize = 16; // 8 + 4 + 4

#[derive(Debug, Clone)]
pub struct Record {
    pub id: u64,
    pub data: Vec<u8>,
    pub timestamp: DateTime<Utc>,
}

impl Record {
    pub fn new(id: u64, data: Vec<u8>) -> Self {
        Record {
            id,
            data,
            timestamp: Utc::now(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let data_len = self.data.len() as u32;
        let total_size = RECORD_HEADER_SIZE + self.data.len();
        let padding = (8 - (total_size % 8)) % 8;
        let mut buffer = Vec::with_capacity(total_size + padding);

        buffer.extend_from_slice(&self.id.to_le_bytes());
        
        let crc = calculate_crc(&self.data);
        buffer.extend_from_slice(&crc.to_le_bytes());
        
        buffer.extend_from_slice(&data_len.to_le_bytes());
        
        buffer.extend_from_slice(&self.data);
        
        buffer.resize(total_size + padding, 0);

        buffer
    }

    pub fn decode(buffer: &[u8]) -> Result<(Self, usize)> {
        if buffer.len() < RECORD_HEADER_SIZE {
            return Err(Error::Storage("Buffer too small for record header".to_string()));
        }

        let id = u64::from_le_bytes(buffer[0..8].try_into().unwrap());
        let stored_crc = u32::from_le_bytes(buffer[8..12].try_into().unwrap());
        let data_len = u32::from_le_bytes(buffer[12..16].try_into().unwrap()) as usize;

        if buffer.len() < RECORD_HEADER_SIZE + data_len {
            return Err(Error::Storage("Buffer too small for record data".to_string()));
        }

        let data = buffer[RECORD_HEADER_SIZE..RECORD_HEADER_SIZE + data_len].to_vec();

        let calculated_crc = calculate_crc(&data);
        if stored_crc != calculated_crc {
            return Err(Error::CrcValidation);
        }

        let total_size = RECORD_HEADER_SIZE + data_len;
        let padding = (8 - (total_size % 8)) % 8;
        let record_size = total_size + padding;

        Ok((
            Record {
                id,
                data,
                timestamp: Utc::now(),
            },
            record_size,
        ))
    }

    pub fn encoded_size(&self) -> usize {
        let total_size = RECORD_HEADER_SIZE + self.data.len();
        let padding = (8 - (total_size % 8)) % 8;
        total_size + padding
    }
}

fn calculate_crc(data: &[u8]) -> u32 {
    let mut hasher = Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_encode_decode() {
        let data = b"hello world".to_vec();
        let record = Record::new(42, data.clone());

        let encoded = record.encode();
        let (decoded, size) = Record::decode(&encoded).unwrap();

        assert_eq!(decoded.id, 42);
        assert_eq!(decoded.data, data);
        assert_eq!(size, encoded.len());
    }

    #[test]
    fn test_record_crc_validation() {
        let data = b"hello world".to_vec();
        let record = Record::new(42, data);

        let mut encoded = record.encode();
        encoded[RECORD_HEADER_SIZE] ^= 0xFF;

        let result = Record::decode(&encoded);
        assert!(matches!(result, Err(Error::CrcValidation)));
    }

    #[test]
    fn test_record_padding() {
        let data = b"test".to_vec();
        let record = Record::new(1, data);
        let encoded = record.encode();
        
        assert_eq!(encoded.len() % 8, 0);
    }
}

