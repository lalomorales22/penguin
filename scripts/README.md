# Scripts

- `start_penguin.sh`
  - Launches Penguin from source with `cargo run -- launch` when no args are provided.
  - Passes through CLI args to `cargo run -- ...`, so `penguin look` and other commands still work.
  - This starts the gateway and opens the dashboard.
- `install_macos_command.sh`
  - Installs a global `penguin` command for macOS by linking `start_penguin.sh` to `~/.local/bin/penguin`.
  - Adds `~/.local/bin` to `~/.zshrc` if needed.
