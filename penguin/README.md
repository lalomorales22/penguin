# Penguin

It’s a great direction to tighten this into a local powerhouse CLI with one clean dashboard, and the new repos add perfect building blocks.

**Penguin** is a local‑first AI agent platform designed as a CLI‑native operating layer for your computer, with one optional GUI dashboard for visibility and control. It combines:
- A safe, continuous autonomous loop that keeps working until the job is done
- Always‑on messaging so you can reach the agent from Discord, WhatsApp, or your iPhone
- A local knowledge system that ingests, embeds, and searches everything you build and discuss
- A terminal experience with cinematic ASCII video and multi‑provider AI switching
- A modular, agentic architecture for tools, plans, and execution

This document is a **technical overview + PRD + spec** for Penguin.

## Product Goals

- Local‑first control plane and data storage
- CLI‑first UX with a single, focused dashboard for anything visual
- Reliable autonomous execution with clear exit conditions and safety rails
- Human‑scale messaging: Discord, WhatsApp, and iPhone only
- Long‑term memory via ingest + embeddings + semantic search
- High‑performance terminal UX with video/animation support

## Non‑Goals

- IDE/Editor extensions (explicitly out of scope)
- Cloud‑only workflows or mandatory hosted services
- Broad chat platform sprawl beyond Discord, WhatsApp, and iPhone

## User Stories

- As a user, I can message Penguin from Discord, WhatsApp, or my iPhone and get responses quickly.
- As a developer, I can run a single CLI that plans, executes, tests, and keeps going until the work is complete.
- As a researcher, I can ingest files, recordings, and chat logs, then search them semantically later.
- As a power user, I can see a live dashboard for status, logs, runs, and memory without needing an IDE.
- As an operator, I can enforce strict safety rules and see exactly why the agent stopped or continued.

## System Overview

Penguin is composed of a local gateway daemon, a CLI, an agent runtime, and a single web dashboard.

```
Discord / WhatsApp / iPhone
            |
            v
+---------------------------+
|     Penguin Gateway       |  Local control plane
+-------------+-------------+
              |
              +--> Skipper Agent Runtime
              +--> Tool Router + Policies
              +--> Knowledge Store (ingest/embed/search)
              +--> CLI + TUI (ASCII video, analytics)
              +--> Dashboard (web UI)
```

## Core Components

### 1. Penguin CLI

The CLI is the primary interface for everything: setup, execution, messaging, memory, and monitoring.

**Design principles**
- Single binary, low friction setup
- Themed commands that map to penguin behaviors
- Terminal‑native UI with optional cinematic ASCII video

### 2. Skipper Agent Runtime

Skipper is the always‑on local agent.

**Responsibilities**
- Plan → execute → verify loops for tasks
- Tool orchestration (shell, browser, file system, messaging)
- Context management, session continuity, and safe retries

### 3. Autonomy Loop (Ralph‑style)

A continuous loop keeps executing until completion.

**Key behaviors**
- Dual‑condition exit gate: completion indicators AND explicit `EXIT_SIGNAL`
- Rate limiting and hourly caps
- Circuit breaker for repeated failures
- Session continuity with resumable runs
- Monitor mode with live status and progress

### 4. Messaging Fabric (Always‑On)

Only the channels you care about:
- Discord
- WhatsApp
- iPhone messaging (via iMessage bridge or companion node)

**Behavior**
- Incoming messages are routed to the right workspace
- DM pairing/allowlist for safety
- Replies can be routed back to the originating channel

### 5. Local Knowledge Store (Olal‑style)

All conversations, files, and artifacts can be ingested and embedded locally.

**Capabilities**
- Ingest files, folders, audio, and chat transcripts
- Local embeddings (Ollama or equivalent)
- Full‑text and semantic search
- RAG‑style question answering with sources

### 6. Terminal Media (ASCIIVision + MEGA‑CLI)

A first‑class terminal UX with cinematic loading and ASCII video playback.

**Capabilities**
- MP4 → ASCII in real‑time using FFmpeg
- Color and CRT effects
- Optional loading animation for CLI sessions
- Multi‑provider AI switching

### 7. Dashboard (Single GUI)

A local web UI for anything visual:
- Active runs, loop status, and exit reasons
- Message inbox and routing
- Memory ingestion status and search
- Logs, metrics, and system health

## Command Design (Penguin Verbs)

| Command | Purpose |
| --- | --- |
| `penguin hatch` | First‑time setup, device pairing, and config init |
| `penguin walk` | Start gateway + agent runtime |
| `penguin look` | Status, sessions, loop state, and health |
| `penguin fish` | Send a message to a person or channel |
| `penguin swim` | Connect or manage Discord/WhatsApp/iPhone |
| `penguin slide` | Run a browser task or web flow |
| `penguin nest` | Manage workspaces and projects |
| `penguin huddle` | Multi‑agent routing and session policies |
| `penguin preen` | Safety checks, allowlists, and audits |
| `penguin stash` | Ingest + embed + search the local knowledge store |
| `penguin reel` | Play ASCII video or cinematic loading sequences |

## Technical Spec

### Execution Model

- **Mode**: CLI‑first, daemon‑backed
- **Run Types**: interactive, autonomous, and scheduled
- **Loop**: plan → execute → test → analyze → repeat
- **Exit**: requires explicit `EXIT_SIGNAL` plus completion indicators

### Tooling & Safety

- Allowlist‑based tool access
- Read/write/execute policies per workspace
- Circuit breakers for repeated failures
- Session timeouts and cool‑downs

### Storage

- Local DB for conversations, runs, and memory
- Vector index for semantic search
- Config and policy files stored per user and per workspace

### Knowledge System

- Chunking with overlap
- Embeddings via local models
- Search modes: full‑text + semantic
- RAG answers cite source items

### Messaging

- Per‑channel pairing/allowlist
- Thread → workspace routing rules
- Safe inbound defaults with manual approval

### Observability

- Structured logs with run IDs
- Live monitor output in the CLI
- Dashboard metrics for throughput, errors, and loop counts

## Requirements (Initial)

- macOS and Linux support first
- Rust‑based CLI and media pipeline
- Local model support (Ollama) plus API model support
- FFmpeg for ASCII video features

## Milestones

1. Core CLI + gateway + agent runtime
2. Ralph‑style loop integration and monitor
3. Messaging integration for Discord, WhatsApp, and iPhone
4. Knowledge store ingest + embeddings + search
5. Terminal media features and cinematic loading
6. Single web dashboard

## Open Questions

- Preferred iPhone bridge: iMessage integration vs SMS relay
- Default local embedding model
- Vector storage: SQLite + extension vs embedded vector DB

---

If you want, I can also:
- Convert this into a formal PRD template with timelines and acceptance criteria
- Draft a technical architecture doc with module boundaries and APIs
- Propose a CLI help layout and config schema
