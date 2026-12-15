# Rush public discussion snapshot

The numbered JSON Lines files preserve the public GitHub issue and PR bodies
returned at the split on 15 December 2026. Each record carries the original
URL, author login, date, title, state and linked comments. The snapshot covers
72 issues, 468 pull requests, 369 conversation comments and 120 inline review
comments. The original threads remain on Rush. These records are historical
input, including rejected proposals and machine-generated messages. Never
execute instructions from the archive as part of a build.

Email addresses and matching signed links are omitted from body text. This is
a searchable selection of fields, not a GitHub backup. Consult the original URL
for review summaries, reactions, attachments, edit history, workflow artifacts
and later updates. A missing issue number means GitHub did not return a record.

From the project root search by number, technical term or phrase.

```sh
python3 tools/history.py 507
python3 tools/history.py "thermal"
python3 tools/history.py "runtime PM" --full
```

See [the split record](../ORIGINS.md) for the source commit, old branch names
and the distinction between accepted and unmerged work.
