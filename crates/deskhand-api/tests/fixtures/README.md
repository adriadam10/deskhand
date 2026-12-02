# fixtures

Answers of a local Zammad 7.3 (zammad-docker-compose, seeded with test tickets; only Zammad's demo users), saved
with `curl … | jq .`. `overview_my_assigned.json` is `GET /ticket_overviews?view=my_assigned` cut to 3 tickets.

Never save answers from a production instance here: they hold customers' data.
