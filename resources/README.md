# resources

Files installed with the app (packaging copies them to their system paths).

| File | Installed to | What |
|---|---|---|
| `deskhand.desktop` | `share/applications/` | Launcher entry; on Wayland it is also how the desktop finds the window's icon (by the `deskhand` app id) |
| `icons/hicolor/scalable/apps/deskhand.svg` | `share/icons/hicolor/scalable/apps/` | App icon, same drawing as `docs/images/logo.svg` |

To try them without a package: copy both under `~/.local/share/` (same subpaths).
