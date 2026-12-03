# Agent instructions

For coding agents working on this repository.

- Layout: `crates/deskhand-api` (REST client, no GUI), `crates/deskhand-html` (Blitz rendering, no Slint),
  `crates/deskhand` (the app, Slint UI in `ui/`); `resources/` (desktop entry and icon); see
  `docs/architecture.md`.
- Code, comments, docs and commit messages in English. Conventional commits (`feat(area): ...`).
- Rust: `cargo fmt` and `cargo clippy -- -D warnings` before committing. Install the hook:
  `git config core.hooksPath tools/git`.
- Never test write operations (replies, state changes, ticket creation) against a production Zammad: an email article
  is sent to a real customer. Use a local Zammad (https://github.com/zammad/zammad-docker-compose).
- The name: do not use "Zammad" in product, crate or domain names (Zammad Foundation trademark policy); "a desktop
  client for Zammad" in descriptions is fine.
- Keep HTML from tickets sanitized (`ammonia`) and remote content blocked by default.
- Checking the interface: `SLINT_MCP_PORT=9315 cargo run -p deskhand --features mcp` serves Slint's MCP server on
  `127.0.0.1:9315` (Streamable HTTP), with tools to read the element tree, click, drag, type and take screenshots of
  the running window. Without the variable (or the feature) nothing listens.
