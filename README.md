# Ratosyne (r6e)

**Ratosyne** (pronounced "RAT-oh-sine", shortened to **r6e**) is a distributed data substrate that provides composable primitives for stateful applications.

## Quick Start

### Build

```powershell
cargo build --release
```

### Run Server

```powershell
# Run with all services enabled
.\target\release\r6e.exe --node-id=node1 --port=6380

# Run only specific services
.\target\release\r6e.exe --node-id=node1 --port=6380 coord
.\target\release\r6e.exe --node-id=node1 --port=6380 log
```

### Use CLI

```powershell
# Log operations
.\target\release\r6e-cli.exe log create prod events --partitions=2
.\target\release\r6e-cli.exe log write prod events 0 "hello world"
.\target\release\r6e-cli.exe log read prod events 0 --offset=0 --limit=10
.\target\release\r6e-cli.exe log end-offset prod events 0

# Coordination operations
.\target\release\r6e-cli.exe coord acquire-lease my-lock --ttl=30
.\target\release\r6e-cli.exe coord renew-lease <token>
.\target\release\r6e-cli.exe coord release-lease <token>
.\target\release\r6e-cli.exe coord put config/db-url "postgres://localhost"
.\target\release\r6e-cli.exe coord get config/db-url
```

## Features

### Log Service

- Append-only, partitioned logs
- Strong durability with CRC32 validation
- Monotonic record IDs
- Segment-based storage (automatic rolling)
- Consistent reads with `read_from` (wait for min_id)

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
  logs/
    {namespace}/
      {log-name}/
        {partition}/
          00000000000000000000.log
          00000000000001000000.log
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

```powershell
cargo test
```

## License

MIT

