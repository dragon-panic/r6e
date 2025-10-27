pub mod service;

use crate::error::{Error, Result};
use chrono::{DateTime, Duration, Utc};
use parking_lot::RwLock;
use std::collections::HashMap;
use uuid::Uuid;

/// Coordination manager for distributed consensus
/// Note: This is a simplified in-memory implementation
/// In production, this would be backed by Raft
pub struct CoordManager {
    leases: RwLock<HashMap<String, Lease>>,
    kv_store: RwLock<HashMap<String, KvEntry>>,
}

#[derive(Debug, Clone)]
struct Lease {
    name: String,
    token: String,
    expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
struct KvEntry {
    value: Vec<u8>,
    version: u64,
}

impl CoordManager {
    pub fn new() -> Self {
        CoordManager {
            leases: RwLock::new(HashMap::new()),
            kv_store: RwLock::new(HashMap::new()),
        }
    }

    pub fn acquire_lease(&self, name: &str, ttl_seconds: u64) -> Result<String> {
        let mut leases = self.leases.write();
        
        if let Some(lease) = leases.get(name) {
            if lease.expires_at > Utc::now() {
                return Err(Error::Coordination(format!("Lease already held: {}", name)));
            }
        }

        let token = Uuid::new_v4().to_string();
        let expires_at = Utc::now() + Duration::seconds(ttl_seconds as i64);

        leases.insert(
            name.to_string(),
            Lease {
                name: name.to_string(),
                token: token.clone(),
                expires_at,
            },
        );

        Ok(token)
    }

    pub fn renew_lease(&self, token: &str) -> Result<bool> {
        let mut leases = self.leases.write();
        
        let lease = leases
            .values_mut()
            .find(|l| l.token == token)
            .ok_or_else(|| Error::LeaseNotFound(token.to_string()))?;

        if lease.expires_at < Utc::now() {
            return Err(Error::LeaseExpired(token.to_string()));
        }

        lease.expires_at = Utc::now() + Duration::seconds(30);
        Ok(true)
    }

    pub fn release_lease(&self, token: &str) -> Result<bool> {
        let mut leases = self.leases.write();
        
        let name = leases
            .iter()
            .find(|(_, l)| l.token == token)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| Error::LeaseNotFound(token.to_string()))?;

        leases.remove(&name);
        Ok(true)
    }

    pub fn get(&self, key: &str) -> Option<(Vec<u8>, u64)> {
        let kv_store = self.kv_store.read();
        kv_store.get(key).map(|entry| (entry.value.clone(), entry.version))
    }

    pub fn put(&self, key: &str, value: Vec<u8>) -> u64 {
        let mut kv_store = self.kv_store.write();
        
        let version = kv_store
            .get(key)
            .map(|e| e.version + 1)
            .unwrap_or(1);

        kv_store.insert(
            key.to_string(),
            KvEntry {
                value,
                version,
            },
        );

        version
    }

    pub fn compare_and_swap(
        &self,
        key: &str,
        old_value: Vec<u8>,
        new_value: Vec<u8>,
        expected_version: u64,
    ) -> Result<u64> {
        let mut kv_store = self.kv_store.write();

        match kv_store.get(key) {
            Some(entry) => {
                if entry.value != old_value || entry.version != expected_version {
                    return Err(Error::CasFailed);
                }

                let new_version = entry.version + 1;
                kv_store.insert(
                    key.to_string(),
                    KvEntry {
                        value: new_value,
                        version: new_version,
                    },
                );

                Ok(new_version)
            }
            None => {
                if expected_version != 0 {
                    return Err(Error::CasFailed);
                }

                kv_store.insert(
                    key.to_string(),
                    KvEntry {
                        value: new_value,
                        version: 1,
                    },
                );

                Ok(1)
            }
        }
    }

    pub fn cleanup_expired_leases(&self) {
        let mut leases = self.leases.write();
        let now = Utc::now();
        leases.retain(|_, lease| lease.expires_at > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_acquire_and_release_lease() {
        let manager = CoordManager::new();

        let token = manager.acquire_lease("my-lock", 30).unwrap();
        assert!(!token.is_empty());

        let result = manager.acquire_lease("my-lock", 30);
        assert!(result.is_err());

        let released = manager.release_lease(&token).unwrap();
        assert!(released);

        let token2 = manager.acquire_lease("my-lock", 30).unwrap();
        assert!(!token2.is_empty());
    }

    #[test]
    fn test_renew_lease() {
        let manager = CoordManager::new();

        let token = manager.acquire_lease("my-lock", 30).unwrap();
        let renewed = manager.renew_lease(&token).unwrap();
        assert!(renewed);

        let invalid = manager.renew_lease("invalid-token");
        assert!(invalid.is_err());
    }

    #[test]
    fn test_kv_operations() {
        let manager = CoordManager::new();

        let version = manager.put("key1", b"value1".to_vec());
        assert_eq!(version, 1);

        let (value, ver) = manager.get("key1").unwrap();
        assert_eq!(value, b"value1");
        assert_eq!(ver, 1);

        let version = manager.put("key1", b"value2".to_vec());
        assert_eq!(version, 2);
    }

    #[test]
    fn test_compare_and_swap() {
        let manager = CoordManager::new();

        manager.put("key1", b"value1".to_vec());

        let version = manager
            .compare_and_swap("key1", b"value1".to_vec(), b"value2".to_vec(), 1)
            .unwrap();
        assert_eq!(version, 2);

        let result = manager.compare_and_swap("key1", b"value1".to_vec(), b"value3".to_vec(), 2);
        assert!(result.is_err());

        let (value, ver) = manager.get("key1").unwrap();
        assert_eq!(value, b"value2");
        assert_eq!(ver, 2);
    }
}

