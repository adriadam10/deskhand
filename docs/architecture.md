# Architecture

deskhand is a Rust workspace with three crates. The split keeps the slow-to-build parts (Slint, Blitz) out of the
loops that do not need them.

```mermaid
flowchart LR
    Z[Zammad REST API] --> A[deskhand-api]
    A --> APP[deskhand]
    H[deskhand-html] --> APP
    APP --> W[Window: views, list, ticket]
```

| Crate | Depends on | Role |
|---|---|---|
| `deskhand-api` | reqwest, serde | Calls the REST API with a personal access token; typed models for users, overviews, tickets, articles and catalogs |
| `deskhand-html` | Blitz, ammonia | Sanitizes article HTML and paints it to pixels; inline images come from `/api/v1/ticket_attachment/…`, remote content is blocked |
| `deskhand` | both, Slint | Three-pane window (`fluent` style, software renderer), account setup, polling |

## Choices

- **REST + token + polling.** Overview counters and notifications are polled every 30 s
  (`GET /ticket_overviews`, `GET /online_notifications`): about 71 ms of server CPU per agent per poll, measured on
  Zammad 7.3. Real-time updates over `/cable` need a session cookie, so they are left for later.
- **Own API client.** The existing `zammad-api` crate does not cover overviews or online notifications, which the
  app is built around; deskhand needs about 15 endpoints.
- **Slint + Blitz, software rendering.** No web view: a native window with a software renderer measured about
  20 MiB, against about 650 MiB for a browser instance with one page. Blitz rendered 20 real HTML articles
  (tables, inline images, quotes) correctly in a prototype.
- **Group signature.** The API does not add it when posting an article; the client fetches the group's signature and
  fills in its placeholders, as the web UI does.
