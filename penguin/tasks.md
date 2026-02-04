# Penguin Tasks

A 6‑phase checklist aligned to `README.md` and `PRD.md`.

**Phase 1 — Foundation**
- [ ] Initialize repo structure in `penguin/` (src/, configs/, scripts/)
- [ ] Define config schema (TOML/JSON) and load path rules
- [ ] Create logging + telemetry primitives (run IDs, structured logs)
- [ ] Decide on primary runtime stack (Rust crates + dependencies)
- [ ] Add basic CLI skeleton with `penguin` help output

**Phase 2 — Gateway + APIs**
- [ ] Implement local gateway HTTP server (default 127.0.0.1:18789)
- [ ] Add REST endpoints from PRD section 7
- [ ] Add WebSocket event stream (runs, logs, messages)
- [ ] Implement workspace model and routing config
- [ ] Add system status + doctor checks

**Phase 3 — Agent Runtime + Autonomy Loop**
- [ ] Implement task run lifecycle (plan → execute → test → analyze → repeat)
- [ ] Add dual‑condition exit gating (`EXIT_SIGNAL` + completion indicators)
- [ ] Add rate limiting + circuit breaker + session timeouts
- [ ] Implement tool router with allowlist policy enforcement
- [ ] Add run monitor view (CLI output + dashboard feed)

**Phase 4 — Messaging Channels**
- [ ] Discord connector (bot + event router)
- [ ] WhatsApp connector (bridge + pairing)
- [ ] iPhone bridge (iMessage relay or SMS relay)
- [ ] DM pairing/allowlist + workspace routing rules
- [ ] End‑to‑end message send/receive flow verified via CLI

**Phase 5 — Knowledge Store (Ingest/Embed/Search)**
- [ ] SQLite schema for runs, messages, knowledge_items, embeddings
- [ ] Ingest pipeline (files, folders, audio, chat logs)
- [ ] Chunking + embeddings via local model
- [ ] Semantic + full‑text search endpoints
- [ ] RAG Q&A with citations

**Phase 6 — Terminal Media + Dashboard**
- [ ] ASCII video player integration (FFmpeg → terminal)
- [ ] Cinematic loading mode for CLI sessions
- [ ] Web dashboard UI served from gateway
- [ ] Dashboard views: runs, inbox, memory, logs
- [ ] Final integration test across CLI, gateway, and dashboard
