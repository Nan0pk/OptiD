# model-hierarchy daily CI fix (run 49506770191 → test 29 "quota SVG map")

`Nan0pk/model-hierarchy` daily job "Python & dashboard contract tests" has failed on every
run since 2026-12-10 21:42 UTC, with `tests/dashboard.test.mjs:510`
(`assert.ok(doc.querySelector('#sub-spotlight svg'))`) as the visible symptom.

## Root cause

`atlasHierarchy` (dashboard/hierarchy.js), `reconcileSubscriptions` (dashboard/model.js) and
`_index_boards` (hierarchy/subscriptions.py) all gated evaluator input on
`status == 'available'`. Freshness status is date-driven from `published_at`:

| board | published_at | warn window | warned (stale) from |
|---|---|---|---|
| arena_text | 2026-11-22 | 14 d | 2026-11-27 |
| livebench | 2026-11-11 | 28 d | 2026-12-10 |

When LiveBench crossed its 28-day warn threshold on 2026-12-10 (its publisher has not
re-published since 2026-11-11; Arena text since 2026-11-22 — both verified unchanged from
the live sources on every daily fetch), the Atlas dropped to a single "available" evaluator
(Artificial Analysis). The shared field ("entries on ≥2 evaluators") emptied, so
`dashboard/export.mjs` wrote `atlas.json: 0 models`, every `evaluation.atlas_score` in
`output/subscriptions.json` went null, and the subscription quota map could not plot —
exactly what the failing assertion checks.

Per METHODOLOGY §1, only snapshots **past their freshness window** (the 90-day expiry) drop
out; warn-level staleness is a disclosure ("Stale snapshot (N days); not a current ranking")
and the clearing contracts are keyed on expiry (tests pin "expires … → scores clear", not
"warns … → scores clear"). The three gates conflated the two levels, so the warn threshold
silently gutted the whole Atlas — the daily job red since 2026-12-10 and the dashboard
without rankings.

## Fix (commit `d2ff2e1` on branch `arena/3c5edc2f-model-hierarchy` in the bundled clone)

- dashboard/hierarchy.js, dashboard/model.js, hierarchy/subscriptions.py: warned
  (`stale`) boards keep contributing (still flagged); only `expired`/`missing`/`invalid`
  drop out and clear scores.
- Regression tests pin stale-contributes / expired-clears on both the Python and JS sides.
- The spotlight contract test now asserts the quota map whenever the published evidence
  supports it and the documented `.sub-empty-map` fallback otherwise, so a genuine 90-day
  publisher pause cannot redden the daily again.
- METHODOLOGY 2.1.4 (heading + version history), version synced to
  pyproject.toml / config/leaderboards.yaml via `scripts/sync_version.py`; published
  artifacts regenerated under the fixed gates (Atlas: 48 models, 14 effort levels).

Verified locally exactly as CI runs them: `pytest -q` (142 passed), `ruff check hierarchy
tests`, `npm test` (30/30), `python -m hierarchy validate`, and the offline smoke
(`boards`, `subscriptions`, `demo --reps 200`). Before the fix, the regenerated pipeline
state reproduces the CI failure (`not ok 29`); after it, everything is green.

## To apply in Nan0pk/model-hierarchy

```sh
cd model-hierarchy
git checkout main && git pull
git am < /path/to/0001-fix-atlas-keep-warned-evaluators-contributing-until-expiry.patch
# or: git apply …patch && commit
pytest -q && npm test        # both suites
```

Then re-run the `daily` workflow (`gh workflow run daily`) — the job regenerates data and
should pass "Python & dashboard contract tests", auto-committing the refreshed outputs.
