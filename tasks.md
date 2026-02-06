# Penguin Tasks

A 6‑phase checklist aligned to `README.md` and `PRD.md`.

**Phase 1 — Foundation**
- [x] Initialize repo structure in `penguin/` (src/, configs/, scripts/)
- [x] Define config schema (TOML/JSON) and load path rules
- [x] Create logging + telemetry primitives (run IDs, structured logs)
- [x] Decide on primary runtime stack (Rust crates + dependencies)
- [x] Add basic CLI skeleton with `penguin` help output

**Phase 2 — Gateway + APIs**
- [x] Implement local gateway HTTP server (default 127.0.0.1:18789)
- [x] Add REST endpoints from PRD section 7
- [x] Add WebSocket event stream (runs, logs, messages)
- [x] Implement workspace model and routing config
- [x] Add system status + doctor checks

**Phase 3 — Agent Runtime + Autonomy Loop**
- [x] Implement task run lifecycle (plan → execute → test → analyze → repeat)
- [x] Add dual‑condition exit gating (`EXIT_SIGNAL` + completion indicators)
- [x] Add rate limiting + circuit breaker + session timeouts
- [x] Implement tool router with allowlist policy enforcement
- [x] Add run monitor view (CLI output + dashboard feed)

**Phase 4 — Messaging Channels**
- [x] Discord connector (bot + event router)
- [x] WhatsApp connector (bridge + pairing)
- [x] iPhone bridge (iMessage relay or SMS relay)
- [x] DM pairing/allowlist + workspace routing rules
- [x] End‑to‑end message send/receive flow verified via CLI

**Phase 5 — Knowledge Store (Ingest/Embed/Search)**
- [x] SQLite schema for runs, messages, knowledge_items, embeddings
- [x] Ingest pipeline (files, folders, audio, chat logs)
- [x] Chunking + embeddings via local model
- [x] Semantic + full‑text search endpoints
- [x] RAG Q&A with citations

**Phase 6 — Terminal Media + Dashboard**
- [x] ASCII video player integration (FFmpeg → terminal)
- [x] Cinematic loading mode for CLI sessions
- [x] Web dashboard UI served from gateway
- [x] Dashboard views: runs, inbox, memory, logs
- [x] Final integration test across CLI, gateway, and dashboard
