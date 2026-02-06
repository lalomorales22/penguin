# Penguin

Penguin is a local-first AI agent platform with a Rust CLI, a local gateway, an autonomous runtime loop, messaging connectors, a SQLite-backed knowledge store, and a polished web dashboard.  
Repository: [github.com/lalomorales22/penguin](https://github.com/lalomorales22/penguin)

**Highlights**
- CLI-first control surface with themed verbs and rich status output
- Local gateway API with WebSocket event stream
- One-command launcher: `penguin` starts the gateway and opens the dashboard
- Autonomous runtime loop with exit gating, rate limits, and circuit breaker
- Messaging adapters with pairing + allowlists:
  - Discord via official Discord HTTP API
  - WhatsApp/iPhone via configurable relay bridge endpoints
- Knowledge store with ingest, chunking, local embeddings, semantic/full-text search, and RAG-style answers
- Persistent control-plane state in SQLite (workspaces, routing rules, policies, channels)
- In-process integration tests for major endpoint flow and restart persistence
- Terminal media: ASCII video playback and cinematic loading animations
- Single dashboard UI served by the gateway

## Latest Updates (February 2026)

- Added macOS global command installer: `./scripts/install_macos_command.sh`
- `penguin` now launches gateway + dashboard by default (`penguin --no-open` supported)
- Launcher script is symlink-safe for `~/.local/bin/penguin` installs
- Dashboard now includes:
  - Command Deck (`hatch`, `preen`, `slide start`)
  - Penguin command glossary
  - Local Ollama model picker and connect flow
- Added local AI API endpoints:
  - `GET /v1/local-ai/ollama/models`
  - `POST /v1/local-ai/ollama/select`
- Improved terminal UX:
  - `penguin --help` output is clean and focused
  - startup logs are not emitted for help output

## Quickstart

**Requirements**
- Rust toolchain (stable)
- `ffmpeg` for `penguin reel` video playback

**Clone and run (source mode)**
```bash
git clone https://github.com/lalomorales22/penguin.git
cd penguin
cargo run -- launch
```

`launch` starts the gateway and opens the GUI at `/dashboard`.

**Initialize setup from CLI (optional)**
```bash
# In a second terminal while the gateway is running:
cargo run -- hatch --name my-workspace --description "local setup"
```

**Open the dashboard**
- [http://127.0.0.1:18789/dashboard](http://127.0.0.1:18789/dashboard)

**Check system status**
```bash
cargo run -- look
cargo run -- look --verbose
```

## Global `penguin` command on macOS

Run once:

```bash
cd penguin
./scripts/install_macos_command.sh
```

Then open a new terminal and run:

```bash
penguin
```

This runs `scripts/start_penguin.sh`, which launches the gateway and opens the dashboard.
Use `penguin --no-open` if you want to skip auto-opening the browser.

## GUI-first workflow

The dashboard now includes:
- **Command Deck**: run `hatch`, `preen`, and `slide start` directly in GUI
- **Penguin Terms**: built-in glossary that explains themed command names
- **Local AI Controls**: Ollama model dropdown (`refresh` + `use model`) for `Ask`

## Penguin verb glossary

- `hatch` = initialize/setup
- `walk` = run gateway server
- `look` = status snapshot
- `slide` = run/session control
- `preen` = health checks
- `stash` = knowledge ingest/search/ask
- `swim` = channel connect/pair

## Screenshots

![Dashboard preview](assets/dashboard/screenshot.svg)


## Demo Walkthrough

1. Start the gateway
```bash
cargo run -- walk
```

2. Open the dashboard
- [http://127.0.0.1:18789/dashboard](http://127.0.0.1:18789/dashboard)

3. Connect a channel (mocked)
```bash
cargo run -- swim connect --channel discord --token YOUR_TOKEN --mock --allow user123
```

4. Pair a user
```bash
cargo run -- swim pair --channel discord --user user123
```

5. Send outbound + simulate inbound
```bash
cargo run -- fish --channel discord --to user123 --message "hello"
cargo run -- fish --inbound --channel discord --from user123 --message "ping"
```

6. Ingest and embed knowledge
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/ingest \
  -H "Content-Type: application/json" \
  -d '{"path":"./docs","tags":["docs","project"]}'

curl -X POST http://127.0.0.1:18789/v1/knowledge/embed \
  -H "Content-Type: application/json" \
  -d '{"scope":"all"}'
```

7. Search and ask
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/search \
  -H "Content-Type: application/json" \
  -d '{"query":"routing rules","mode":"semantic","limit":5}'

curl -X POST http://127.0.0.1:18789/v1/knowledge/ask \
  -H "Content-Type: application/json" \
  -d '{"question":"How does routing work?","top_k":3,"mode":"rag"}'
```

8. Try the cinematic CLI
```bash
cargo run -- reel --loading --duration 5
```

## Core CLI Commands

After installing the global command, replace `cargo run -- <command>` with `penguin <command>`.
Examples:
- `cargo run -- look` → `penguin look`
- `cargo run -- slide list` → `penguin slide list`
- `cargo run -- stash ask --question "..."` → `penguin stash ask --question "..."`

**Setup + system**
- Start gateway + open GUI:
```bash
cargo run -- launch
```
- Start the gateway:
```bash
cargo run -- walk
```
- Initialize setup (creates/uses a workspace, enables defaults, runs doctor checks):
```bash
cargo run -- hatch --name my-workspace --description "local setup"
```
- Run checks:
```bash
cargo run -- preen --checks permissions,channels,storage,models
```
- Snapshot status:
```bash
cargo run -- look --verbose
```

**Runs**
```bash
cargo run -- slide start --task "build release notes" --mode autonomous
cargo run -- slide list
cargo run -- slide show --id <run-uuid>
cargo run -- slide stop --id <run-uuid> --reason user_request
```

**Workspaces + policy + routing**
```bash
cargo run -- nest create --name team-alpha --description "alpha workspace"
cargo run -- nest policy --workspace <workspace-uuid> --read true --write false --exec echo,git
cargo run -- huddle --workspace <workspace-uuid> --channels discord --users user123 --priority 5
```

**Messaging**
- Connect a channel:
```bash
cargo run -- swim connect --channel discord --token YOUR_TOKEN --mock
```
- Real connector mode:
  - `discord` uses `--token` and validates against `GET /users/@me`
  - `whatsapp` and `iphone` use `--relay` or `--bridge-host` and validate via `GET /health`
  - `whatsapp` can also connect with `--session`/`--pairing-code`/allowlists, but non-mock outbound delivery still requires a relay bridge
  - bridge send path: `POST /<channel>/send` (fallback: `POST /send`)
- Real connector examples:
```bash
cargo run -- swim connect --channel discord --token YOUR_BOT_TOKEN --allow user123
cargo run -- swim connect --channel whatsapp --relay http://127.0.0.1:3000 --allow user123
cargo run -- swim connect --channel iphone --bridge-host 127.0.0.1:3000 --allow user123
```
- Pair a user:
```bash
cargo run -- swim pair --channel discord --user user123
```
- Send outbound:
```bash
cargo run -- fish --channel discord --to user123 --message "hello"
```
- Simulate inbound:
```bash
cargo run -- fish --inbound --channel discord --from user123 --message "ping"
```

**Knowledge**
```bash
cargo run -- stash ingest --path ./docs --tags docs,project
cargo run -- stash embed --scope changed
cargo run -- stash search --query "routing rules" --mode semantic --limit 5
cargo run -- stash ask --question "How does routing work?" --top-k 3 --mode rag
cargo run -- stash ask --question "Summarize latest notes" --model llama3.2:3b
cargo run -- stash recent --limit 10
```

**Terminal media**
```bash
cargo run -- reel --loading --duration 5
cargo run -- reel --input /path/to/video.mp4 --width 96 --height 54 --fps 12
```

## Gateway API

The gateway exposes JSON APIs with a WebSocket event stream.

**System**
- `POST /v1/setup/init`
- `POST /v1/system/start`
- `GET /v1/system/status`
- `POST /v1/system/doctor`

**Runs**
- `POST /v1/runs`
- `GET /v1/runs`
- `GET /v1/runs/:id`
- `POST /v1/runs/:id/stop`

**Messaging**
- `POST /v1/messages/send`
- `POST /v1/messages/inbound`
- `GET /v1/messages/inbox`
- `POST /v1/channels/connect`
- `POST /v1/channels/pair`

**Workspace + policy + routing**
- `POST /v1/workspaces`
- `POST /v1/policies`
- `POST /v1/routing/rules`

**Knowledge store**
- `POST /v1/knowledge/ingest`
- `POST /v1/knowledge/embed`
- `POST /v1/knowledge/search`
- `POST /v1/knowledge/ask`
- `GET /v1/knowledge/recent`

**Local AI (Ollama)**
- `GET /v1/local-ai/ollama/models`
- `POST /v1/local-ai/ollama/select`

**Observability**
- `GET /v1/logs`
- `GET /v1/events` (WebSocket)

## Connector Contract

`POST /v1/channels/connect` can return:
- `connected`
- `pairing_required` (includes a generated `pairing_code`)

**Discord**
- Connect validation: `GET https://discord.com/api/v10/users/@me`
- Send: `POST https://discord.com/api/v10/channels/{channel_id}/messages` with `{ "content": "..." }`

**WhatsApp / iPhone relay bridge**
- Health check: `GET <relay>/health`
- Preferred send route: `POST <relay>/<channel>/send`
- Fallback send route: `POST <relay>/send`
- Payload:
```json
{
  "channel": "whatsapp|iphone",
  "to": "recipient-id",
  "message": "text",
  "thread": "optional-thread"
}
```

## Persistence

The gateway restores and persists these records in `penguin.db`:
- workspaces
- routing rules
- policies
- connected channels (including pairing/allowlist state)
- runs, messages, knowledge items, embeddings

Control-plane state survives gateway restarts.

## Knowledge Store Usage

**Ingest**
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/ingest \
  -H "Content-Type: application/json" \
  -d '{"path":"./docs","tags":["docs","project"]}'
```

**Embed**
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/embed \
  -H "Content-Type: application/json" \
  -d '{"scope":"all"}'
```

**Search**
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/search \
  -H "Content-Type: application/json" \
  -d '{"query":"routing rules","mode":"semantic","limit":5}'
```

**Ask (RAG)**
```bash
curl -X POST http://127.0.0.1:18789/v1/knowledge/ask \
  -H "Content-Type: application/json" \
  -d '{"question":"How does routing work?","top_k":3,"mode":"rag"}'
```

## Configuration

- Default config search path: `./penguin.toml` or `./configs/penguin.toml`
- User config fallback uses platform config dirs (`ProjectDirs`), e.g. macOS: `~/Library/Application Support/com.penguin.Penguin/config/config.toml`
- Override with `PENGUIN_CONFIG=/path/to/config.toml`
- Data directory is resolved at startup (see logs). Default is platform data dirs (macOS example: `~/Library/Application Support/com.penguin.Penguin`). SQLite is stored as `penguin.db` in that directory.

## Runtime Safety

- Exit-signal gating in the runtime loop before final completion
- Rate limiting and circuit breaker for repeated failures
- Tool allowlists per workspace (read/write/exec policies)

## Current Runtime Behavior

The runtime loop infrastructure is active (plan/execute/test/analyze stages, rate limits, circuit breaker, timeout), but task execution is currently scaffolded around a policy-checked shell command (`echo penguin`) as the baseline executor.

## Testing

```bash
cargo test
```

Current test coverage includes:
- major gateway endpoint flow (setup, channels, messaging, runs, knowledge)
- restart persistence for workspaces/routing/policies/channels

## Repository Layout

- `src/gateway.rs` — HTTP API + WebSocket events + dashboard server
- `src/runtime.rs` — autonomous loop, rate limiting, circuit breaker
- `src/knowledge.rs` — SQLite schema, ingest, embeddings, search, RAG
- `src/reel.rs` — ASCII video + cinematic loading mode
- `assets/dashboard/` — dashboard UI
- `configs/` — default TOML config

## Notes

- `penguin reel` requires `ffmpeg` available on `PATH`.
- `cargo check` may fail without network access for crate downloads.
- For non-mock Discord sends, `fish --to` should be a channel ID.
- `hatch` calls the local gateway (`/v1/setup/init`), so run `walk` first.
