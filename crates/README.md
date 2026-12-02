# crates

| Crate | What |
|---|---|
| `deskhand-api/` | Thin client for the Zammad REST API: the endpoints deskhand uses, typed with serde. No GUI; tests run against a local Zammad |
| `deskhand-html/` | Article HTML to pixels: sanitizing (ammonia), layout and painting with Blitz, inline images, remote content blocked. No Slint; renders to PNG for quick checks |
| `deskhand/` | The app (binary): Slint UI in `ui/`, account, views, ticket list and thread |

How they fit together: [`docs/architecture.md`](../docs/architecture.md).

Checking HTML rendering without the app: `cargo run --release -p deskhand-html --example render -- SAMPLES_DIR OUT_DIR`
writes one PNG per saved article and prints layout and paint times (format of `SAMPLES_DIR` in the example's header).
