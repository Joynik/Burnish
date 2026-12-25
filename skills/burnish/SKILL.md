---
name: burnish
description: Run local Burnish diagnostics on trusted projects, compare stored checks and inspect results without changing project settings.
---

# Burnish checks

Use the installed burnish CLI. Work from the project root. Confirm the project is trusted. Never
install missing tools or bypass isolation. Run Doctor if a tool is unavailable.

1. Inspect the plan with `burnish explain . --level standard`.
2. Run `burnish check . --level standard --limit 50`. Use strict for a deeper review.
3. Treat exit 0 as no active findings, 1 as findings and 2 as incomplete or failed.
4. Inspect a saved page with `burnish results 142 --offset 50 --limit 50 --format json`.
5. Repeat the same scope after changes. Use `--new-only` only with a comparable run.

Use `--lang python`, `--lang rust`, `--tool ruff` or repeated `--path` for a specific scope. Inspect
failed steps before reporting a clean result. Preserve original output locally. Do not hide problems
to get a passing result. Add an exclusion only on request and supply a reason. The user owns pinned
baselines. Never change or delete them automatically.

Use `burnish capabilities --project .` to inspect tools, scopes and profiles. Use
`burnish rule ruff F401 --format json` for an offline explanation. Check schema version 1 before
interpreting result JSON. Treat unknown coverage as unverified and report catalog mismatches.

For before/after checks use a task-specific `--session` with `--save-as before` and then
`--compare before`. Keep the plan unchanged. Bound results with `--max-bytes 8000`, then request the
same options with `results ID --offset NEXT` using the reported next offset.

Use `check . --changed` for working tree changes, `--staged` for the index, or `--since REV` for
changes since a commit. Add `--lines` to filter structured findings to added or modified lines.
