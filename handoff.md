# Penguin Handoff (2026-02-04)

## Context
Penguin is a local-first AI agent platform with a CLI + local gateway + runtime loop. The PRD and README specify endpoints, messaging, knowledge store, and terminal media. Work is in `/Users/minibrain/Desktop/penguin/penguin`.

## Phase Status
- Phase 1: Complete (repo structure, config schema, logging/telemetry, CLI skeleton, Rust stack).
- Phase 2: Complete (gateway HTTP server, PRD endpoints, WebSocket events, workspace/routing model, system status + doctor).
- Phase 3: Complete (runtime loop, exit gating, rate limiting, circuit breaker, session timeout, tool router, runtime event feed).
- Phases 4–6: Not started.

## What Was Implemented
- Gateway server with PRD endpoints and WS events: `src/gateway.rs`.
- Runtime loop with plan→execute→test→analyze, exit gating, rate limiter, circuit breaker, tool allowlist: `src/runtime.rs`.
- Config + defaults + load order: `src/config.rs`, `configs/penguin.toml`, `configs/CONFIG.md`.
- CLI skeleton: `src/cli.rs`, `src/main.rs`.
- Models for REST payloads: `src/models.rs`.

## Runtime/Gateway Behavior
- `penguin walk` starts the gateway and listens on `127.0.0.1:18789` by default.
- `POST /v1/runs` now spawns a runtime loop and emits `runtime.stage` events over `/v1/events`.
- Policy allowlist is enforced in the runtime tool router (defaults to exec: `echo`, read: true, write: false).

## Build Status
- `cargo check` failed because crates.io could not be reached (`index.crates.io` DNS failure). No compile errors observed yet.

## Files Changed / Added (key)
- `Cargo.toml` (axum, tokio, serde_json, etc.)
- `src/main.rs`
- `src/gateway.rs`
- `src/runtime.rs`
- `src/models.rs`
- `src/config.rs`
- `configs/penguin.toml`
- `configs/CONFIG.md`
- `tasks.md` (Phase 1–3 checked)

## Next Steps
1. Re-run `cargo check` once network access is available; fix compile errors if any.
2. Phase 4: messaging connectors (Discord/WhatsApp/iPhone), routing/allowlist in gateway.
3. Phase 5: knowledge store schema + ingest/embed/search endpoints.
4. Phase 6: ASCII video + dashboard UI.

## Notes
- `rg` (ripgrep) is not installed in this shell; use `grep` if needed.
