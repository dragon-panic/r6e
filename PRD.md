# Ratosyne (r6e) Product Requirements Document

**Version:** 0.1  
**Date:** October 26, 2025  
**Status:** Draft

## Overview

**Ratosyne** (pronounced "RAT-oh-sine", shortened to **r6e**) is a distributed data substrate that provides composable primitives for stateful applications. It is the "Kubernetes of data" - offering high-level abstractions over low-level storage concerns.

**Etymology:** From "ratos" (Greek: easy/simple) + "Mnemosyne" (Greek goddess of memory). The r6e abbreviation represents r + 6 letters + e.

## Design Principles

1. **Single binary**: One executable that can perform all roles
2. **Simple deployment**: Works on bare metal, VMs, containers, or Kubernetes
3. **Relative paths**: All file operations relative to working directory
4. **Minimal dependencies**: Start lean, optimize later
5. **Composable**: Higher-level structures built from simpler primitives
6. **Durable by default**: All writes are safe and validated

## Goals

- Provide append-only **Log** primitive with strong durability guarantees
- Provide **Stream** abstraction for pub/sub patterns with consumer groups
- Provide **Key-Value** store with configurable consistency and compaction
- Provide **Coordination** service for leader election and distributed locks
- Support **partitioning** for horizontal scalability
- Support **namespacing** for multi-tenancy
- Achieve **strong durability** with CRC/SHA validation
- Enable **consistent reads** with monotonic identifiers
- Run anywhere: single machine to distributed clusters

## Non-Goals (v0.1)

- Inverted indexes (future)
- Graph indexes (future)
- SQL interface (future)
- S3 tiering (future, optimization)
- Cross-datacenter replication (future)
- Fine-grained access control (future)
- Built-in monitoring/metrics (future)

## Architecture

### Single Binary Model

```
r6e [global-options] <role> [role-options]
```

**Roles:**
- `coord` - Coordination service (Raft-based)
- `log` - Log broker
- `stream` - Stream processor (wraps log with consumer groups)
- `kv` - Key-value store (wraps log with compaction)
- `all` - Run all services in one process (for development)

**Single Port:** All services listen on one port and use RPC namespacing:
- `/coord/*` - Coordination RPCs
- `/log/*` - Log RPCs
- `/stream/*` - Stream RPCs
- `/kv/*` - Key-value RPCs

### Process Architecture

```
┌─────────────────────────────────────┐
│           r6e Process               │
│  ┌──────────────────────────────┐   │
│  │  RPC Router (HTTP)           │   │
│  └──────────────────────────────┘   │
│           │         │         │     │
│     ┌─────┘    ┌────┘    ┌────┘     │
│     ▼          ▼         ▼          │
│  ┌─────┐  ┌──────┐  ┌──────┐        │
│  │Coord│  │ Log  │  │  KV  │        │
│  └─────┘  └──────┘  └──────┘        │
│     │          │         │          │
│     └──────────┴─────────┘          │
│              ▼                      │
│        ┌──────────┐                 │
│        │ Storage  │                 │
│        └──────────┘                 │
└─────────────────────────────────────┘
              │
              ▼
      ./data/ (working dir)
```

## Core Components

### 1. Coordination (coord)

**Purpose:** Distributed consensus, leader election, configuration management

**Implementation:**
- Use existing Raft crate (e.g., `raft-rs` or `tikv/raft`)
- Store cluster membership, partition assignments, schema registry
- Provide lease-based leader election
- Linearizable read/write guarantees

**Namespace Structure:**
```
/coord/leases/{lease-name}
/coord/config/{key}
/coord/assignments/{resource}
```

**Key Operations:**
- `AcquireLease(name, ttl)` → `LeaseToken`
- `RenewLease(token)` → `bool`
- `ReleaseLease(token)` → `bool`
- `Get(key)` → `value`
- `Put(key, value)` → `version`
- `CompareAndSwap(key, old, new)` → `bool`

**File Layout:**
```
./data/
  raft/
    log/           # Raft log entries
    snapshots/     # Raft snapshots
  meta/
    cluster.json   # Cluster metadata
```

### 2. Log

**Purpose:** Append-only, partitioned, replicated write-ahead log

**Namespace Structure:**
```
/log/{namespace}/{log-name}/{partition}
```

Example: `/log/prod/user-events/0`

**Key Properties:**
- **Monotonic IDs**: Each record gets unique, sequential ID within partition
- **Durability**: fsync after write, CRC32 or SHA256 validation per record
- **Immutability**: Records never modified after write
- **Replication**: Configurable replication factor (1-N)
- **Retention**: Time-based or size-based

**Record Format:**
```
┌────────────┬──────────┬──────────┬─────────┬──────────┐
│ ID (u64)   │ CRC (u32)│ Len (u32)│ Data    │ Padding  │
│ 8 bytes    │ 4 bytes  │ 4 bytes  │ N bytes │ align 8  │
└────────────┴──────────┴──────────┴─────────┴──────────┘
```

**Key Operations:**
- `Append(namespace, log, partition, data)` → `RecordID`
- `Read(namespace, log, partition, offset, limit)` → `[Record]`
- `ReadFrom(namespace, log, partition, min_id)` → `[Record]` (wait until min_id available)
- `GetEndOffset(namespace, log, partition)` → `RecordID`

**Consistency Guarantees:**
- Writes return only after successful replication to min-in-sync replicas
- `ReadFrom(min_id)` blocks until partition has records >= min_id (for read-after-write consistency)

**File Layout:**
```
./data/
  logs/
    {namespace}/
      {log-name}/
        {partition}/
          meta.json                    # partition metadata
          00000000000000000000.log     # segment file
          00000000000000000000.index   # offset → file position
          00000000000000000000.crc     # CRC validation index
          00000000000001000000.log     # next segment
          ...
```

**Segment Files:**
- Roll when size exceeds threshold (configurable, e.g., 100MB)
- Immutable once sealed
- Deleted based on retention policy

### 3. Stream

**Purpose:** Pub/sub with consumer groups, exactly-once semantics

**Built on:** Log (stream is a log + consumer group coordination)

**Namespace Structure:**
```
/stream/{namespace}/{stream-name}/{partition}
/stream/{namespace}/{stream-name}/consumers/{group-id}
```

**Consumer Groups:**
- Multiple consumers, one processes each partition
- Offset tracking via coordination service
- Automatic partition rebalancing

**Key Operations:**
- `Publish(namespace, stream, key, data)` → `RecordID`
- `Subscribe(namespace, stream, group, handler)` → `Subscription`
- `Commit(namespace, stream, group, partition, offset)` → `bool`
- `GetOffset(namespace, stream, group, partition)` → `RecordID`

**File Layout:**
```
./data/
  streams/
    {namespace}/
      {stream-name}/
        # Uses log storage under the hood
        # Consumer offsets stored in coord
```

### 4. Key-Value Store

**Purpose:** Queryable key-value storage with compaction

**Built on:** Log (KV store is a log + index + compaction)

**Namespace Structure:**
```
/kv/{namespace}/{store-name}
```

**Index Types:**
- `hash` - O(1) point lookups
- `range` - O(log n) point lookups, range scans

**Key Operations:**
- `Put(namespace, store, key, value)` → `Version`
- `Get(namespace, store, key)` → `(value, version)`
- `GetAtVersion(namespace, store, key, min_version)` → `(value, version)` (wait for min_version)
- `Delete(namespace, store, key)` → `Version` (writes tombstone)
- `Scan(namespace, store, start, end, limit)` → `[KV]` (range index only)

**Compaction:**
- Background process merges log segments
- Strategies:
  - `last-write-wins` - Keep only latest value per key
  - `tombstone` - Remove deleted keys
  - `ttl` - Remove expired keys

**File Layout:**
```
./data/
  kv/
    {namespace}/
      {store-name}/
        wal/                       # write-ahead log
          00001.wal
        index/
          level0/                  # LSM-tree levels
            001234.sst
            001234.bloom
            001234.index
          level1/
            002345.sst
            ...
          manifest.json            # current SSTables
        snapshots/
          snapshot-{timestamp}.tar.gz
```

**SSTable Format:**
- Sorted string table (key → value)
- Bloom filter for quick negative lookups
- Index for binary search

## Configuration

**Minimal config:** `config.yaml` in working directory

```yaml
# Server
server:
  host: 0.0.0.0
  port: 6380
  
# Cluster
cluster:
  node-id: node1
  coordinators:
    - node1:6380
    - node2:6380
    - node3:6380

# Roles to run
roles:
  - coord
  - log
  - stream
  - kv

# Log settings
log:
  segment-size: 100MB
  default-replication: 3
  min-in-sync: 2
  retention:
    default: 7d

# KV settings
kv:
  cache-size: 1GB
  compaction:
    strategy: last-write-wins
    trigger-segments: 10
```

**Command line overrides:**
```bash
r6e --port=6380 --node-id=node1 --coord=node1:6380,node2:6380
```

## API Design

**Protocol:** HTTP/JSON

**Namespace routing:** First path segment determines service

```
POST /log/write
POST /log/read
GET  /log/info

POST /stream/publish
POST /stream/subscribe
POST /stream/commit

POST /kv/put
GET  /kv/get
POST /kv/scan
DELETE /kv/delete

POST /coord/lease/acquire
POST /coord/lease/renew
POST /coord/lease/release
```

**Example Request:**
```json
POST /log/write
{
  "namespace": "prod",
  "log": "user-events",
  "partition": 0,
  "data": "base64-encoded-data"
}

Response:
{
  "id": 123456,
  "timestamp": "2025-10-26T12:34:56Z"
}
```

**Example Consistent Read:**
```json
POST /log/read
{
  "namespace": "prod",
  "log": "user-events",
  "partition": 0,
  "min_id": 123456,  // Wait until this ID is available
  "limit": 100
}

Response:
{
  "records": [
    {"id": 123456, "data": "..."},
    {"id": 123457, "data": "..."}
  ],
  "end_offset": 123500
}
```

**Example KV with Version Check:**
```json
POST /kv/get
{
  "namespace": "prod",
  "store": "user-profiles",
  "key": "user:123",
  "min_version": 5  // Wait until at least version 5
}

Response:
{
  "value": "base64-encoded",
  "version": 5,
  "timestamp": "2025-10-26T12:34:56Z"
}
```

## Deployment Patterns

### Local Development
```bash
mkdir dev-cluster && cd dev-cluster
r6e --node-id=node1 --port=6380
```

### Multi-Node Cluster
```bash
# Node 1
cd /opt/r6e/node1
r6e --node-id=node1 --coord=node1:6380,node2:6380,node3:6380

# Node 2
cd /opt/r6e/node2
r6e --node-id=node2 --coord=node1:6380,node2:6380,node3:6380

# Node 3
cd /opt/r6e/node3
r6e --node-id=node3 --coord=node1:6380,node2:6380,node3:6380
```


## CLI Tool

```bash
# Cluster management
r6e-cli cluster status
r6e-cli cluster members

# Log operations
r6e-cli log create prod/user-events --partitions=16
r6e-cli log write prod/user-events/0 --data="hello"
r6e-cli log read prod/user-events/0 --offset=0 --limit=10
r6e-cli log tail prod/user-events/0

# KV operations
r6e-cli kv create prod/users --index=hash
r6e-cli kv put prod/users user:123 '{"name":"Alice"}'
r6e-cli kv get prod/users user:123
r6e-cli kv scan prod/users --start=user:100 --end=user:200

# Stream operations
r6e-cli stream create prod/events --partitions=8
r6e-cli stream publish prod/events --key=user123 --data="event"
r6e-cli stream consume prod/events --group=analytics

# Coordination
r6e-cli coord lease acquire my-lock --ttl=30s
r6e-cli coord lease list
```

## Dependencies (Rust)

**Minimal set:**
- `tokio` - Async runtime
- `tonic` - gRPC (or `hyper` for HTTP/2)
- `prost` - Protobuf
- `serde` / `serde_json` - Serialization
- `raft-rs` or `tikv/raft` - Raft consensus
- `crc32fast` - CRC validation
- `sha2` - SHA validation
- `memmap2` - Memory-mapped files
- `parking_lot` - Better locks

**Optional optimizations (add later):**
- `rocksdb` - If we want to replace custom LSM implementation
- `lz4` / `zstd` - Compression
- `jemalloc` - Better allocator

## Success Criteria

**For v0.1:**
1. Single binary runs all services
2. 3-node cluster with replication works
3. Log writes are durable with CRC validation
4. Consistent reads work (ReadFrom with min_id)
5. KV store with compaction works
6. Consumer groups work
7. Can run locally with `r6e --node-id=test`
8. Basic CLI tool works
9. Documentation and examples

## Future Enhancements

- Inverted indexes (Lucene-style)
- Graph indexes
- SQL interface
- S3 tiering for cold data
- Cross-datacenter replication
- Fine-grained access control
- Monitoring and metrics
- Backup/restore tools
- Schema evolution
- CDC (Change Data Capture)
- Transaction coordinator for multi-partition transactions

---

**This is the foundation.** Simple primitives that compose into complex data structures. The spontaneous order of data systems.