# Issue tracker

Use Local Markdown for specs and tickets.

- Give each feature a directory under `.scratch/<feature-slug>/`.
- Save the spec as `spec.md` in that directory.
- Save each implementation ticket as `issues/<NN>-<slug>.md`, numbered from `01`.
- Record triage state in a `Status:` line near the top of the ticket. Use the values in `triage-labels.md`.
- Append comments and conversation history under `## Comments`.

When a skill asks you to publish a spec or ticket, create its file at the corresponding path. When a skill asks you to fetch a ticket, read its path or find its number within the relevant feature directory.

## Wayfinding

- Store the map at `.scratch/<effort>/map.md` and its numbered tickets in `.scratch/<effort>/issues/`.
- Record each ticket's type with `Type:` and list dependencies by number with `Blocked by:`.
- Take the first open, unclaimed ticket by number whose blockers are all resolved. Set `Status: claimed` before starting.
- Append the result under `## Answer`, set `Status: resolved`, and add a summary and link to the map's Decisions-so-far section.
