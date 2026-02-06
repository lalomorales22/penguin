# Penguin Config

**Format**: TOML

**Default file name**: `penguin.toml`

**Load order (first match wins)**
1. `PENGUIN_CONFIG` environment variable path
2. `./penguin.toml`
3. `./configs/penguin.toml`
4. User config path
5. Built-in defaults

**User config path**
- macOS: `~/Library/Application Support/Penguin/config.toml`
- Linux: `~/.config/penguin/config.toml`

**Schema**
```toml
[gateway]
host = "127.0.0.1"
port = 18789

[logging]
level = "info"
json = false

[runtime]
max_calls_per_hour = 100
max_failures = 3
session_timeout_sec = 86400
max_loop_count = 12

# Optional override
# data_dir = "/absolute/path/to/penguin-data"
```

**Defaults**
- `gateway.host`: `127.0.0.1`
- `gateway.port`: `18789`
- `logging.level`: `info`
- `logging.json`: `false`
- `runtime.max_calls_per_hour`: `100`
- `runtime.max_failures`: `3`
- `runtime.session_timeout_sec`: `86400`
- `runtime.max_loop_count`: `12`
- `data_dir`: platform user data directory, or `./.penguin` fallback
