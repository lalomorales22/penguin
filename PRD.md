# Penguin PRD (Technical)

This PRD is written for a CLI‑native, local‑first AI system that can be built end‑to‑end using only this PRD and the existing `README.md`.

## 1. Product Summary

**Penguin** is a local powerhouse CLI app with a single web dashboard for anything visual. It combines:
- A continuous autonomous loop that plans, executes, tests, and repeats until completion
- Always‑on messaging (Discord, WhatsApp, iPhone)
- Local memory (ingest + embed + semantic search)
- Terminal media (ASCII video + cinematic loading)
- Modular, agentic architecture for tools and execution

## 2. Goals

- **CLI‑first**: All core actions are available via CLI commands.
- **Local‑first**: Data stays on device; no mandatory cloud dependency.
- **Always‑on**: The agent is reachable through Discord, WhatsApp, and iPhone.
- **Autonomous but safe**: Explicit exit gating + circuit breakers + rate limits.
- **Technical depth**: Endpoints, schemas, and workflows are fully specified.

## 3. Non‑Goals

- IDE extensions
- Broad channel support beyond Discord, WhatsApp, and iPhone
- Cloud‑only hosted agent

## 4. System Architecture

```
Discord / WhatsApp / iPhone
            |
            v
+---------------------------+    REST + WS + Webhooks
|       Penguin Gateway     |<-------------------------+
|  Local control plane      |                          |
+-------------+-------------+                          |
              |                                        |
              +--> Skipper Agent Runtime               |
              +--> Tool Router + Policies              |
              +--> Knowledge Store (SQLite + vectors)  |
              +--> CLI + TUI (ASCII video)             |
              +--> Web Dashboard (local UI)            |
```

## 5. Core Components

### 5.1 Gateway (Local Control Plane)

**Responsibilities**
- Accept CLI and dashboard requests
- Expose REST and WebSocket APIs
- Route messages from external channels
- Manage sessions, tasks, and policies
- Store run logs and system state

**Implementation**
- Local HTTP server (default `127.0.0.1:18789`)
- REST + WebSocket (JSON payloads)
- Optional TLS for remote access

### 5.2 Skipper Agent Runtime

**Responsibilities**
- Plan → execute → test → analyze loop
- Tool orchestration (shell, filesystem, browser, messaging)
- Session continuity and retry logic

**Implementation**
- Agent loop runs in a separate process (or worker thread)
- Structured tool invocation schema
- Deterministic exit gating (see Section 8)

### 5.3 Knowledge Store (Olal‑style)

**Responsibilities**
- Ingest files, folders, audio, chat transcripts
- Chunking + embeddings
- Full‑text + semantic search
- RAG‑style answering with citations

**Implementation**
- SQLite for metadata + full‑text
- Vector index (sqlite‑vss or local embedded vector DB)
- Embeddings via local model (Ollama or equivalent)

### 5.4 Messaging Fabric

**Channels**
- Discord
- WhatsApp
- iPhone messaging

**Implementation**
- Discord bot (gateway events)
- WhatsApp bridge (Baileys or equivalent)
- iPhone: iMessage bridge (macOS host) or SMS relay

**Security**
- DM pairing/allowlist
- Workspace routing rules by channel/room/user

### 5.5 CLI + TUI

**Responsibilities**
- Primary control surface
- JSON output for automation
- Optional cinematic ASCII video loading

**Implementation**
- Rust CLI (ratatui + crossterm)
- ASCII video playback via FFmpeg

### 5.6 Dashboard (Single GUI)

**Responsibilities**
- Visualize runs, logs, memory, and channel status
- Provide a minimal web UI for deep inspection

**Implementation**
- Local web UI served by gateway
- WS for real‑time updates

## 6. CLI Command Map

| Command | Action | Gateway Endpoint |
| --- | --- | --- |
| `penguin hatch` | Initialize config + pairing | `POST /v1/setup/init` |
| `penguin walk` | Start gateway + agent | `POST /v1/system/start` |
| `penguin look` | Status & sessions | `GET /v1/system/status` |
| `penguin fish` | Send message | `POST /v1/messages/send` |
| `penguin swim` | Connect channels | `POST /v1/channels/connect` |
| `penguin nest` | Workspace management | `POST /v1/workspaces` |
| `penguin huddle` | Agent routing rules | `POST /v1/routing/rules` |
| `penguin preen` | Health + safety checks | `POST /v1/system/doctor` |
| `penguin stash` | Ingest/embed/search | `POST /v1/knowledge/*` |
| `penguin reel` | Play ASCII video | Local CLI (no endpoint) |

## 7. API Specification (Gateway)

### 7.1 System

**`POST /v1/system/start`**
```json
{ "mode": "interactive" | "autonomous", "workspace_id": "uuid" }
```

**`GET /v1/system/status`**
```json
{ "status": "running", "uptime_sec": 1234, "active_sessions": 2 }
```

**`POST /v1/system/doctor`**
```json
{ "checks": ["permissions", "channels", "storage", "models"] }
```

### 7.2 Sessions + Runs

**`POST /v1/runs`**
```json
{ "task": "string", "mode": "interactive|autonomous", "workspace_id": "uuid" }
```

**`GET /v1/runs/:id`**
```json
{ "id": "uuid", "status": "running|complete|failed", "loop_count": 4, "exit_signal": false }
```

**`POST /v1/runs/:id/stop`**
```json
{ "reason": "user_request" }
```

### 7.3 Messaging

**`POST /v1/messages/send`**
```json
{ "channel": "discord|whatsapp|iphone", "to": "string", "message": "string" }
```

**`POST /v1/channels/connect`**
```json
{ "channel": "discord|whatsapp|iphone", "config": { "token": "..." } }
```

### 7.4 Knowledge Store

**`POST /v1/knowledge/ingest`**
```json
{ "path": "/abs/or/rel/path", "tags": ["string"] }
```

**`POST /v1/knowledge/embed`**
```json
{ "scope": "all|changed|path", "path": "/path/optional" }
```

**`POST /v1/knowledge/search`**
```json
{ "query": "string", "mode": "semantic|fulltext", "limit": 10 }
```

**`POST /v1/knowledge/ask`**
```json
{ "question": "string", "top_k": 5, "mode": "rag" }
```

### 7.5 Tools + Policies

**`POST /v1/policies`**
```json
{ "workspace_id": "uuid", "rules": { "read": true, "write": false, "exec": ["npm", "git"] } }
```

## 8. Autonomous Loop Spec (Ralph‑style)

**Loop sequence**
1. Plan (break task into actionable steps)
2. Execute (run commands, edit files, call tools)
3. Test (run tests or validation steps)
4. Analyze (summarize progress + detect completion)
5. Repeat until exit conditions met

**Exit conditions**
- Must detect completion indicators **and** an explicit `EXIT_SIGNAL=true` in the response

**Safety controls**
- Rate limit (default 100 calls/hour)
- Circuit breaker after repeated failures
- Session timeout (default 24 hours)
- Max loop count (configurable)

## 9. Data Model (SQLite)

### Tables (minimum)

**runs**
- id (uuid)
- workspace_id
- status
- created_at
- updated_at
- loop_count
- exit_signal

**messages**
- id (uuid)
- channel
- sender
- text
- timestamp
- workspace_id

**knowledge_items**
- id (uuid)
- path
- type (file|audio|chat)
- tags
- created_at
- updated_at

**embeddings**
- item_id
- chunk_id
- vector
- model

## 10. Knowledge Pipeline

1. **Ingest** → file/audio/chat is registered in DB
2. **Chunk** → break into fixed‑size chunks with overlap
3. **Embed** → generate vectors using local model
4. **Index** → store in vector table
5. **Search** → semantic + full‑text

## 11. Dashboard Spec

**Views**
- System status (uptime, active runs)
- Run detail (loop count, last tool, exit reason)
- Messaging inbox (Discord/WhatsApp/iPhone)
- Knowledge store (ingest status + search)
- Logs and diagnostics

## 12. Build Plan (Phases)

1. **Gateway + CLI skeleton**
2. **Agent runtime + autonomy loop**
3. **Messaging integration (Discord, WhatsApp, iPhone)**
4. **Knowledge store + embeddings**
5. **ASCII video + TUI polish**
6. **Dashboard UI**

## 13. Acceptance Criteria (MVP)

- `penguin hatch` sets up config and starts gateway
- `penguin walk` runs an autonomous loop that completes a simple task end‑to‑end
- Messages can be sent and received from Discord and WhatsApp
- iPhone messages route through chosen bridge and respond
- Ingest + embed + semantic search works on local files
- ASCII video can be played from CLI via `penguin reel`
- Dashboard shows run status and knowledge search

## 14. Open Questions

- Preferred iPhone bridge (iMessage vs SMS relay)
- Vector DB implementation (sqlite‑vss vs embedded vector DB)
- Default embedding model (Ollama vs local alternative)

---

This PRD is intended to be buildable as‑is by a CLI‑first agent (Codex) without additional documents.
