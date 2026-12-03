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
| `deskhand-api` | reqwest, serde | Calls the REST API with a personal access token; typed models for users, overviews, tickets, articles, catalogs, form attributes, core workflow answers and the instance's reply settings; ticket updates, tags, follows, new articles (with attachments and a state change in one request) and shared drafts, with a read-only switch |
| `deskhand-html` | Blitz, ammonia | Sanitizes article HTML and paints it to pixels; inline images come from `/api/v1/ticket_attachment/…`, remote content is blocked |
| `deskhand` | both, Slint, pulldown-cmark, arboard, rfd | Three-pane window (`fluent` style, software renderer), account setup, polling, sidebar, reply editor (Markdown to HTML, local drafts, attachments from the file chooser or the clipboard) |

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
- **Replies like the web.** Recipients, "reply all", quoting and the time accounting question follow the web UI
  (Zammad 7.3's `email/reply.ts`, the `ui_ticket_zoom_article_*` settings and the core workflow's `time_accounting`
  flag); the editor holds Markdown and sends HTML with the signature before the quote. Text modules, signatures,
  system addresses and time types come from `GET /signshow`, which any agent can read.
- **Attachments by paste, not drop.** Slint 1.19 on winit 0.30 does not receive files dropped from another app on
  Wayland; files copied in the file manager and pasted with Ctrl+V (`text/uri-list` on the clipboard) and pasted
  images are attached instead, besides the XDG file chooser.
- **Local drafts.** What is being written is saved a second after the last key to the user's data directory, one file
  per ticket, so closing the app loses nothing; colleagues' shared drafts from the web can be loaded and are deleted
  by Zammad when the reply is sent.
