# fixtures

Answers of a local Zammad 7.3 (zammad-docker-compose, seeded with test tickets; only Zammad's demo users), saved
with `curl … | jq .`. `overview_my_assigned.json` is `GET /ticket_overviews?view=my_assigned` cut to 3 tickets.

Never save answers from a production instance here: they hold customers' data.

`ticket_all.json` is `GET /tickets/3?all=true` and `core_workflow.json` is `POST /core_workflows/perform` for that
ticket (`{"screen": "edit", "class_name": "Ticket", "params": {"id": 3, "group_id": 1, "state_id": 3}}`), on an
instance with one custom ticket field of each common type (`producto` select, `canales` multiselect, `area` tree,
`urgente` boolean, `referencia` input, `notas` textarea, `horas` integer, `entrega` date, `cita` datetime).

`signshow.json` is `GET /signshow` for a test agent cut to what a reply needs: 4 ticket attributes, the reply and
time accounting settings, and the `Group`, `Signature`, `EmailAddress`, `TextModule` and `TicketTimeAccountingType`
assets (two text modules and two time types created for the tests). `shared_draft.json` is
`GET /tickets/3/shared_draft` after saving a draft with `PUT` on the same path.
