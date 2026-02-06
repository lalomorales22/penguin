# References

This workspace keeps the source repos **read‑only** under `references/` so Penguin can borrow patterns without mixing build systems or languages.

## Layout

- `penguin/` — the new Penguin codebase (build here)
- `references/` — source projects used for reference only

## Reference Repos

- `references/ralph-claude-code`
  - Use for the **autonomous loop** design: dual‑condition exit gate, rate limits, session continuity, and circuit breakers.

- `references/openclaw`
  - Use for the **local gateway + always‑on messaging** pattern and channel routing.
  - Only the Discord/WhatsApp/iPhone channel concepts are in‑scope for Penguin.

- `references/olal`
  - Use for **ingest → embed → search** flows, local DB patterns, and CLI command structure.

- `references/kilocode`
  - Use for **agentic architecture**, multi‑mode concepts, and CLI workflow patterns (no extensions).

- `references/asciivision`
  - Use for **ASCII video playback** (FFmpeg → terminal) and CRT effects.

- `references/asciivision/mega-cli`
  - Use for **terminal TUI**, cinematic loading, and multi‑provider switching patterns.

## Working Rules

- Treat everything under `references/` as read‑only.
- Build Penguin exclusively inside `penguin/`.
- If you need to borrow a pattern, translate it into Penguin’s stack instead of importing code directly.
