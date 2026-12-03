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
| `deskhand-api` | reqwest, serde | Calls the REST API with a personal access token; typed models for users, overviews, tickets, articles, catalogs, form attributes and core workflow answers; ticket updates, tags and follows, with a read-only switch |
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
- **Sidebar follows Zammad's core workflow.** Which fields show, which are mandatory and which values a select
  allows (the owners of a group, for example) come from `POST /core_workflows/perform`, asked again after every
  change, as the web UI does; labels of custom fields come from the form attributes (`GET /tickets/:id?all=true`,
  and `GET /signshow` for the list headers), which agents without admin rights can read. Each change is saved at
  once with only the fields it touched, so two agents changing different fields do not overwrite each other; a
  change that leaves a mandatory field empty (a pending state without its date) waits for it and both go together.
- **Read-only mode.** `DESKHAND_READ_ONLY=1` makes the API client refuse every change before it leaves, for trying
  the app against a production instance.
- **Group signature.** The API does not add it when posting an article; the client fetches the group's signature and
  fills in its placeholders, as the web UI does.
