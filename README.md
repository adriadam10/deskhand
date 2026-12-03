<p align="center"><img src="docs/images/logo.svg" width="128" alt="deskhand logo"></p>

<h1 align="center">deskhand</h1>

<p align="center">
  <b>A fast, native desktop client for <a href="https://zammad.org">Zammad</a>, written in Rust.</b>
</p>

Work your tickets from the desktop without a browser tab: views, threads, replies, notifications in the system tray.

> **Status: early development.** Account, views, ticket list and thread work; tickets can be changed from the
> sidebar (state, priority, owner, group, custom fields, title, tags, follow) and answered from the reply editor
> under the thread (email, note, call). Notifications come next.

deskhand is an independent project, not affiliated with or endorsed by the Zammad Foundation or Zammad GmbH.

## Why

There is no desktop app for Zammad on Linux: only the web UI, a few command-line tools and mobile apps. A new
browser instance with one page open takes about 650 MiB; a native window with a software renderer takes about
20 MiB (both measured on KDE Plasma 6, Wayland).

## Planned for the first release

- **Notifications**: the same ones as Zammad's bell (`/online_notifications`, so each agent's notification settings
  apply), polled every 30 s; desktop notifications with *Open* and *Mark as read*, unread count on the taskbar icon,
  system tray icon.
- **Views**: your Zammad overviews with their counters and columns, in a three-pane window (views, list, ticket);
  double-click opens a ticket in a tab.
- **Ticket thread**: sanitized HTML, inline images, remote images blocked until you allow them, quotes and long
  articles folded, attachments opened with the system app.
- **Replies**: email, internal note or phone; Markdown editor with preview, text modules (`::`), group signature,
  state change on send, local drafts, attachments.
- **Ticket sidebar**: state, priority, owner, group, custom fields, tags, subscribe.
- **Search** tickets, customers and organizations with Zammad's search syntax; create tickets.
- **Offline reading** from a local cache, single instance, autostart in the tray.
- English and Spanish; keyboard shortcuts.

Linux first (KDE Plasma and GNOME on Wayland).

## How it works

- Zammad's REST API with a personal access token (stored in the system keyring: KWallet or GNOME Keyring).
- UI: [Slint](https://slint.dev); HTML rendering: [Blitz](https://github.com/DioxusLabs/blitz) (no web view, no JavaScript).
- `reqwest` + `tokio`, `notify-rust`, `ksni` (StatusNotifierItem tray), `zbus`, `keyring`, `rusqlite`.
- Code layout: [`crates/`](crates/README.md); design: [`docs/architecture.md`](docs/architecture.md).

## Building

Rust stable and, on Debian/Ubuntu, `libfontconfig-dev libxkbcommon-dev`:

```sh
cargo run -p deskhand
```

Before committing: `git config core.hooksPath tools/git` (runs `cargo fmt --check`); CI also runs
`cargo clippy -- -D warnings` and the tests.

## License

[GPL-3.0](LICENSE).
