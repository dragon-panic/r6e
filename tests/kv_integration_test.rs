use r6e::kv::{KvManager, service::KvService};
use r6e::log::LogManager;
use std::sync::Arc;
use tempfile::TempDir;

#[test]
fn test_kv_full_lifecycle() {
    let temp_dir = TempDir::new().unwrap();
    
    // Create log manager (for WAL)
    let log_manager = Arc::new(
        LogManager::new(temp_dir.path().join("logs"), 1024).unwrap()
    );
    
    // Create KV manager
    let kv_manager = Arc::new(
        KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap()
    );
    
    // Create KV service
    let kv_service = KvService::new(kv_manager);
    
    // Create a KV store
    kv_service.create_store("prod", "users", 4).unwrap();
    
    // Put some values
    let token1 = kv_service
        .put("prod", "users", 0, b"user:1".to_vec(), b"Alice".to_vec())
        .unwrap();
    
    let token2 = kv_service
        .put("prod", "users", 0, b"user:2".to_vec(), b"Bob".to_vec())
        .unwrap();
    
    let token3 = kv_service
        .put("prod", "users", 1, b"user:3".to_vec(), b"Charlie".to_vec())
        .unwrap();
    
    // Verify tokens are sequential within partitions
    assert_eq!(token1.partition, 0);
    assert_eq!(token2.partition, 0);
    assert_eq!(token3.partition, 1);
    assert!(token2.offset > token1.offset);
    
    // Get values
    let entry = kv_service
        .get("prod", "users", 0, b"user:1", None)
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"Alice");
    
    let entry = kv_service
        .get("prod", "users", 0, b"user:2", None)
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"Bob");
    
    let entry = kv_service
        .get("prod", "users", 1, b"user:3", None)
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"Charlie");
    
    // Scan range
    let entries = kv_service
        .scan("prod", "users", 0, b"user:1", b"user:3", 10)
        .unwrap();
    assert_eq!(entries.len(), 2);
    
    // Update a value
    let token4 = kv_service
        .put("prod", "users", 0, b"user:1".to_vec(), b"Alice Updated".to_vec())
        .unwrap();
    assert!(token4.offset > token2.offset);
    
    // Get updated value
    let entry = kv_service
        .get("prod", "users", 0, b"user:1", None)
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"Alice Updated");
    
    // Delete a value
    kv_service
        .delete("prod", "users", 0, b"user:2".to_vec())
        .unwrap();
    
    // Verify deletion
    let entry = kv_service
        .get("prod", "users", 0, b"user:2", None)
        .unwrap();
    assert!(entry.is_none());
    
    // Scan should only return non-deleted entries
    let entries = kv_service
        .scan("prod", "users", 0, b"user:1", b"user:3", 10)
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].key, b"user:1");
}

#[test]
fn test_kv_memtable_flush() {
    let temp_dir = TempDir::new().unwrap();
    
    let log_manager = Arc::new(
        LogManager::new(temp_dir.path().join("logs"), 1024).unwrap()
    );
    
    let kv_manager = Arc::new(
        KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap()
    );
    
    kv_manager.create_store("test", "data", 1).unwrap();
    
    // Write many entries to trigger memtable flush
    for i in 0..1000 {
        let key = format!("key:{:04}", i);
        let value = format!("value:{}", i);
        kv_manager
            .put("test", "data", 0, key.as_bytes().to_vec(), value.as_bytes().to_vec())
            .unwrap();
    }
    
    // All entries should still be readable
    for i in 0..1000 {
        let key = format!("key:{:04}", i);
        let value = format!("value:{}", i);
        
        let entry = kv_manager
            .get("test", "data", 0, key.as_bytes(), None)
            .unwrap()
            .unwrap();
        
        assert_eq!(entry.value.unwrap(), value.as_bytes());
    }
    
    // Scan should work across memtable and SSTables
    let entries = kv_manager
        .scan("test", "data", 0, b"key:0000", b"key:0010", 100)
        .unwrap();
    assert_eq!(entries.len(), 10);
}

#[test]
fn test_kv_consistency_tokens() {
    let temp_dir = TempDir::new().unwrap();
    
    let log_manager = Arc::new(
        LogManager::new(temp_dir.path().join("logs"), 1024).unwrap()
    );
    
    let kv_manager = Arc::new(
        KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap()
    );
    
    kv_manager.create_store("prod", "sessions", 1).unwrap();
    
    // Write a value
    let token1 = kv_manager
        .put("prod", "sessions", 0, b"session:1".to_vec(), b"data1".to_vec())
        .unwrap();
    
    // Read with exact version should work
    let entry = kv_manager
        .get("prod", "sessions", 0, b"session:1", Some(token1.offset))
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"data1");
    
    // Update the value
    let token2 = kv_manager
        .put("prod", "sessions", 0, b"session:1".to_vec(), b"data2".to_vec())
        .unwrap();
    
    assert!(token2.offset > token1.offset);
    
    // Read latest should get updated value
    let entry = kv_manager
        .get("prod", "sessions", 0, b"session:1", None)
        .unwrap()
        .unwrap();
    assert_eq!(entry.value.unwrap(), b"data2");
}

#[test]
fn test_kv_multiple_partitions() {
    let temp_dir = TempDir::new().unwrap();
    
    let log_manager = Arc::new(
        LogManager::new(temp_dir.path().join("logs"), 1024).unwrap()
    );
    
    let kv_manager = Arc::new(
        KvManager::new(log_manager, temp_dir.path().join("kv")).unwrap()
    );
    
    kv_manager.create_store("prod", "distributed", 4).unwrap();
    
    // Write to different partitions
    for partition in 0..4 {
        for i in 0..10 {
            let key = format!("key:p{}:{}", partition, i);
            let value = format!("value:p{}:{}", partition, i);
            kv_manager
                .put("prod", "distributed", partition, key.as_bytes().to_vec(), value.as_bytes().to_vec())
                .unwrap();
        }
    }
    
    // Read from different partitions
    for partition in 0..4 {
        for i in 0..10 {
            let key = format!("key:p{}:{}", partition, i);
            let value = format!("value:p{}:{}", partition, i);
            
            let entry = kv_manager
                .get("prod", "distributed", partition, key.as_bytes(), None)
                .unwrap()
                .unwrap();
            
            assert_eq!(entry.value.unwrap(), value.as_bytes());
        }
    }
}

