# Ratosyne (r6e)

**Ratosyne** (pronounced "RAT-oh-sine", shortened to **r6e**) is a distributed data substrate that provides composable primitives for stateful applications.

## Quick Start

### Build

```bash
cargo build --release
```

### Run Server

```bash
# Run with all services enabled
./target/release/r6e --node-id=node1 --port=6380

# Run only specific services
./target/release/r6e --node-id=node1 --port=6380 coord
./target/release/r6e --node-id=node1 --port=6380 log
```

### Use CLI

```bash
# Log operations
./target/release/r6ectl log create prod events --partitions=2
./target/release/r6ectl log write prod events 0 "hello world"
./target/release/r6ectl log read prod events 0 --offset=0 --limit=10
./target/release/r6ectl log end-offset prod events 0

# KV operations
./target/release/r6ectl kv create prod users --partitions=4
./target/release/r6ectl kv put prod users 0 "user:1" "Alice"
./target/release/r6ectl kv get prod users 0 "user:1"
./target/release/r6ectl kv scan prod users 0 "user:1" "user:999" --limit=10
./target/release/r6ectl kv delete prod users 0 "user:1"

# Coordination operations
./target/release/r6ectl coord acquire-lease my-lock --ttl=30
./target/release/r6ectl coord renew-lease <token>
./target/release/r6ectl coord release-lease <token>
./target/release/r6ectl coord put config/db-url "postgres://localhost"
./target/release/r6ectl coord get config/db-url
```

## Features

### Log Service

- Append-only, partitioned logs
- Strong durability with CRC32 validation
- Monotonic record IDs
- Segment-based storage (automatic rolling)
- Consistent reads with `read_from` (wait for min_id)

### Key-Value Store (NEW!)

- Built on top of log for durability (write-ahead log)
- LSM-tree architecture (MemTable + SSTables)
- Automatic compaction
- Consistency tokens for read-your-writes guarantees
- Partitioned for horizontal scalability
- Put, Get, Delete, Scan operations

### Coordination Service

- Distributed consensus (Raft-based)
- Lease-based leader election
- Key-value storage with versioning
- Compare-and-swap operations

## Architecture

```
┌─────────────────────────────────────┐
│           r6e Process               │
│  ┌──────────────────────────────┐  │
│  │  HTTP/JSON Router (axum)     │  │
│  └──────────────────────────────┘  │
│           │         │               │
│     ┌─────┘    ┌────┘               │
│     ▼          ▼                    │
│  ┌─────┐  ┌──────┐                 │
│  │Coord│  │ Log  │                 │
│  └─────┘  └──────┘                 │
│     │          │                    │
│     └──────────┘                    │
│              ▼                      │
│        ┌──────────┐                │
│        │ Storage  │                │
│        └──────────┘                │
└─────────────────────────────────────┘
              │
              ▼
      ./data/ (working dir)
```

## API Endpoints

All endpoints use JSON for request/response bodies. Binary data is base64-encoded.

### Log Service
- `POST /log/create` - Create a new log
- `POST /log/append` - Append data to a log partition
- `POST /log/read` - Read records from a log partition
- `POST /log/read_from` - Read records starting from min_id (consistent reads)
- `GET /log/end_offset` - Get the current end offset of a partition

### Key-Value Service
- `POST /kv/create` - Create a new KV store
- `POST /kv/put` - Put a key-value pair
- `POST /kv/get` - Get a value by key
- `POST /kv/delete` - Delete a key
- `POST /kv/scan` - Scan a range of keys

**Note:** HTTP endpoints not yet implemented. Use CLI or Rust API.

### Coordination Service
- `POST /coord/lease/acquire` - Acquire a lease
- `POST /coord/lease/renew` - Renew an existing lease
- `POST /coord/lease/release` - Release a lease
- `POST /coord/get` - Get a key-value pair
- `POST /coord/put` - Put a key-value pair
- `POST /coord/cas` - Compare-and-swap operation

## Storage Layout

```
./data/
  logs/                          # Write-ahead logs
    {namespace}/
      {log-name}/
        {partition}/
          00000000000000000000.log
          00000000000001000000.log
          ...
  kv/                            # KV store data
    {namespace}/
      {store-name}/
        {partition}/
          00000000000000000000.sst   # SSTable files
          00000000000000000001.sst
          ...
```

## Configuration

Create a `config.yaml` file:

```yaml
server:
  host: 0.0.0.0
  port: 6380

cluster:
  node-id: node1
  coordinators:
    - node1:6380

roles:
  - all

log:
  segment-size: 104857600  # 100MB
  default-replication: 1
  min-in-sync: 1
  retention:
    default: 7d
```

## Testing

```bash
# Run all tests
cargo test

# Run only KV tests
cargo test --lib kv

# Run integration tests
cargo test --test kv_integration_test
```

## Usage Examples

### CLI Workflow Example

```bash
# Create a KV store for user profiles with 4 partitions
r6ectl kv create prod users --partitions=4

# Store some user data (partition 0)
r6ectl kv put prod users 0 "user:alice" "Alice Smith"
r6ectl kv put prod users 0 "user:bob" "Bob Jones"
r6ectl kv put prod users 1 "user:charlie" "Charlie Brown"

# Retrieve a value
r6ectl kv get prod users 0 "user:alice"
# Output: Value: Alice Smith (version: 0)

# Scan a range of keys
r6ectl kv scan prod users 0 "user:a" "user:z" --limit=10
# Output:
# Found 2 entries:
#   user:alice = Alice Smith (version: 0)
#   user:bob = Bob Jones (version: 1)

# Update a value
r6ectl kv put prod users 0 "user:alice" "Alice Cooper"

# Delete a value
r6ectl kv delete prod users 0 "user:bob"
```

### Using the KV Store (Rust API)

```rust
use r6e::kv::{KvManager, service::KvService};
use r6e::log::LogManager;
use std::sync::Arc;

// Create managers
let log_manager = Arc::new(LogManager::new("./data/logs".into(), 100_000_000)?);
let kv_manager = Arc::new(KvManager::new(log_manager, "./data/kv".into())?);
let kv_service = KvService::new(kv_manager);

// Create a KV store with 4 partitions
kv_service.create_store("prod", "users", 4)?;

// Put a value
let token = kv_service.put(
    "prod", 
    "users", 
    0, 
    b"user:123".to_vec(), 
    b"Alice".to_vec()
)?;

// Get a value with consistency guarantee
let entry = kv_service.get("prod", "users", 0, b"user:123", Some(token.offset))?;
println!("Value: {:?}", entry.unwrap().value);

// Scan a range
let entries = kv_service.scan(
    "prod", 
    "users", 
    0, 
    b"user:100", 
    b"user:200", 
    10
)?;

// Delete a value
kv_service.delete("prod", "users", 0, b"user:123".to_vec())?;
```

## License

MIT

