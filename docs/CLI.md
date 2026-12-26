# Burnish CLI

Use the bundled executable or create its optional link in `~/.local/bin` from
[Agents](DESKTOP.md#agent-links). The desktop can remain closed.

## Check a project

```sh
burnish check .
burnish check --project ~/Dev/Atlas --level strict --lang python
burnish check --project . --path src/auth.py --path src/client.py
burnish check . --profile python-strict --format json
burnish check . --tool ruff --severity error --limit 50
burnish check . --new-only --summary
```

Use a positional project root or `--project`, never both. The default root is the current directory.
Paths select targets inside that root. A tool may scan the full project to preserve imports. The
report identifies any filtering after a full scan.

Choose a level (`light`, `standard`, `strict`) or an explicit profile. Each language can map a level
to a different profile. Use `--lang python,typescript` for a subset. TypeScript uses the JavaScript
profile unless mapped separately. An explicit profile takes precedence. Omit the language filter to
include all configured languages. A missing level mapping fails the request even in this mode. The
same settings apply in the desktop and CLI. Registration is optional.

## Inspect before launch

```sh
burnish doctor
burnish doctor --project .
burnish doctor --tool ruff
burnish explain --project . --level strict
burnish explain --project . --tool ruff
```

Doctor checks tool paths, trust, timeouts and the Cargo manifest. It probes built-in tool versions
inside the sandbox and warns about catalog differences. Use `--no-doctor` to skip preflight for one
invocation. Isolation remains mandatory. Explain prints the resolved steps as JSON. Use
`burnish jobs` to inspect the queue and `burnish cancel 12` to cancel job 12.

Automatic checks in both clients reuse successful version and rule coverage probes for up to 24
hours. Each project keeps one entry per tool. Changing the executable, environment or effective
preset invalidates that entry. Clearing the tool cache removes it. Manual Doctor, replay previews
and preset previews always probe again. Launchers, script wrappers and installed catalog packs use
fresh probes.

Burnish still checks paths, trust and isolation on every run. Doctor caching does not reuse findings
or enable incremental checks. Set the cache quota to zero to disable reuse.

## Replay a check

```sh
burnish history
burnish replay 42
burnish replay 42 --saved
burnish replay 42 --saved --run
```

Without `--run`, the CLI prints a JSON preview. Review the project, scope, selected settings and
differences. For rule changes, compare the `added` and `removed` arrays even when counts match. Use
`--accept-changes` with `--run` only after reviewing differences or a missing snapshot. A changed
custom command also requires `--accept-commands`. Neither option grants trust. Review the live
definition in the tool editor first.

If a report lacks a settings snapshot, the preview shows `"legacy": true`. Review it before using
`--run --accept-changes` with current settings. These reports reject `--saved`.

The default uses current profiles. `--saved` applies the recorded tool selection and effective
presets once. Both modes use the original request scope, current files, installed tools and live
command definitions. A replay creates a new run and never reassigns a session name. A named
comparison uses the original comparison run ID. That run must still exist.

## Read saved results

```sh
burnish history
burnish results 142 --format compact
burnish results 142 --format json --offset 50 --limit 50
burnish results 142 --format original
burnish results 142 --tool ruff --severity error --new-only
```

Compact is the default. JSON preserves structured fields and run status. Original exposes captured
tool output. Diagnostic filters require parsed records. A page reports total, returned and remaining
counts. Requesting a different page does not rerun the check.

Compare with a pinned baseline or the previous comparable run. Pinning replaces only the baseline
with the same profile, effective plan and set of paths. Path order does not matter. Incomplete
checks, text-only findings and external project settings prevent pinning. A severity change counts
as a new finding and resolves the previous severity. If any step uses project configuration
(including the built-in Bun check), Burnish skips automatic comparison because external rules may
have changed. Check comparison warnings before interpreting changes. Excluded findings remain
available. Agent exclusions require a reason. A missing tool, incomplete parse or cancelled step
must never be interpreted as a clean run.

## Exit codes

- 0 means no matching findings.
- 1 means matching findings or a text tool with a findings exit code.
- 2 means a failed or incomplete check, invalid request or unavailable comparison.

A failed Cargo or Clippy build keeps its diagnostics and returns 2 even when filters hide all
errors. With `results --tool`, JSON reports `status` for the selection, `run_status` for the
unfiltered run and `exit_code` for the process. Any incomplete step forces exit code 2. On `check`,
`--tool` restricts execution itself.

Use `burnish exclude 142 --tool ruff --rule F401 --path app.py --reason "Public re-export"` for a
matching finding in run 142. Add `--directory` for a directory. CLI exclusions are marked Agent. Use
`--include-excluded` to inspect them. Original streams always retain excluded records.

## Investigate a comparison

```sh
burnish results 142 --change existing --sort severity --search auth
burnish results 142 --change resolved --format json
burnish exclusions --project .
```

Use `--change` with new, existing or resolved. Resolved results describe an earlier run. They do not
count as active findings. Sort by severity, file, tool, rule or change before paging.

## Discover tools and rules offline

```sh
burnish capabilities --project . --format json
burnish rule ruff F401 --lang ru
burnish rule clippy needless_return --format json
```

Capabilities reports configured paths, profile names and supported scopes. Run it only for trusted
projects. Version probes run inside the sandbox for built-in integrations. Custom tools are never
started by discovery. A null version means the version was not verified.

Check and result JSON, capabilities and rule responses carry `schema_version` and `burnish_version`.
Doctor reports catalog matches separately from the requested selectors. A null `verified_active` is
unknown. A catalog match alone cannot prove a rule ran.

## Repeated findings

Burnish uses normalized source lines and nearby declaration names to distinguish repeated
diagnostics. These hints are heuristic. For unavailable source or files larger than 4 MiB, Burnish
falls back to matching tool, path, rule and message. Inspect uncertain duplicates with
`--change ambiguous`. A new-only query returns exit code 2 if ambiguity prevents a reliable answer.

## Exclusion review

Use `exclude --expires-days 7` to limit an agent exclusion to one week. Omit the option to leave it
open-ended. Inspect `exclusions` for state, match count and last use. Disabled and expired rules no
longer hide diagnostics. Missing paths and three consecutive misses on comparable full checks flag
an exclusion for review. Burnish keeps the record until you explicitly remove it.

## Compare work within an agent session

```sh
burnish check . --session feature-a --save-as before --level strict
burnish check . --session feature-a --compare before --level strict --format json
burnish check . --level strict --compare 142
burnish results 143 --format json --max-bytes 8000 --offset 0
```

Names last seven days and protect runs from automatic pruning. Clearing history removes them. Saving
the same name again replaces it only within that project and session. Omit `--session` for the
shared default namespace. Numeric comparisons select a run ID. Incompatible plans return 2.

A byte limit prioritizes severity unless an explicit sort is supplied. Repeat the same filter, sort
and byte limit with `--offset` set to `next_offset`. Increase the budget if one complete finding
cannot fit. Original streams are never truncated. A tiny budget can only return an error indicator.

## Check Git changes

```sh
burnish check . --changed
burnish check . --staged --lines
burnish check . --since main --lines
```

Use a trusted repository root. Changed and since compare the working tree to HEAD or a commit and
include untracked, non-ignored files. Staged checks use an isolated index checkout. Local untracked
dependencies may be unavailable in it. No dependency installation takes place. Line scope filters
structured findings to added or edited lines. It cannot hide execution errors. Renames are treated
as additions at the new path. Deleted paths are omitted. Empty selections return 2 instead of
silently widening to the whole project. Use a configured absolute Git path in `paths.git` if needed.

## Review a change

```sh
burnish check . --review --level light
burnish check . --staged --gate strict --require-tool ruff --format json
burnish check . --since main --lines --gate standard --max-new-warnings 2
burnish results 142 --max-new-errors 0 --deny-excluded
```

`--review` defaults to changed files. Burnish checks the committed versions in a temporary checkout
using a private Git index. It then checks the selected working tree or staged files with the same
plan. With `--lines`, each side uses its own hunk ranges. New files start with no baseline findings.
The summary covers selected files, new errors and warnings, existing, resolved, ambiguous and
excluded findings. Deleted files are outside this comparison. External project settings, including
Bun presets, prevent review. Use a compatible profile or run a plain scoped check.

A gate uses the complete run before display filters or pagination. Git scopes automatically request
review unless you select a saved comparison. Other scopes require a compatible saved baseline.
Strict permits zero new errors and warnings. Standard permits zero new errors and five new warnings.
Override either count with `--max-new-errors` or `--max-new-warnings`. Gate flags without a named
policy start from strict limits. Use `--require-tool ruff,ty` for mandatory checks. This does not
add tools to the plan. Use `--deny-excluded` to block active exclusions that match findings.

A passing gate returns 0. A breached limit returns 1. Missing tools or baselines, incomplete checks,
unstructured results and ambiguous active findings return 2. JSON keeps the filtered status and
reports the decision in `quality` and `exit_code`. Set the policy again to evaluate a saved run.

## Inspect a numbered finding

```sh
burnish check . --level light --format agent --max-bytes 8000
burnish results 142 --format agent --offset 50
burnish finding 142 51 --lang ru --format json
```

Agent JSON includes the run ID, step statuses, counts, exit code, next offset and compact items.
Each item contains the one-based number, path, line, column, severity, tool, rule, change and
message. Numbers follow stored order across filters and sorting. Resolved findings follow current
findings. The inspector uses the installed catalog and reads local source on demand. A missing or
changed file, an older run without a content hash or a file above 4 MiB has no excerpt.

## Reuse clean files

Use `burnish check . --level light --incremental` to reuse verified clean Python files on repeated
direct Ruff checks. Burnish checks the plan, file contents and tool identity. It records only clean
runs without stderr. Staged checks, external settings, preview rules, launchers and unsupported
selectors or file types use regular execution. Other tools still run normally.

## Local history upgrade

Opening history upgrades earlier databases to schema 4 in a single SQLite transaction. Keep a copy
before switching versions. Older Burnish builds cannot open upgraded databases. An interrupted or
invalid migration rolls back. Burnish stores raw output and stderr separately. Older runs without a
severity index use the full reader. Database files can retain unused pages for reuse.
