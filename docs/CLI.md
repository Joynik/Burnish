# Burnish CLI design preview

These examples describe the proposed CLI. The current scaffold has no runnable Burnish commands. The
desktop bundle will include the CLI. Installing its command link will be optional.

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
to a different profile. Omit the language filter to include all configured languages. The same
settings apply in the desktop and CLI. Registration is optional.

## Inspect before launch

```sh
burnish doctor
burnish doctor --project .
burnish doctor --tool ruff
burnish explain --project . --level strict
burnish explain --project . --tool ruff --rule F401
```

Doctor checks tool availability, compatibility and storage. Each check runs Doctor unless
`--no-doctor` applies to that invocation. Protection checks always run. Explain shows the effective
settings, inherited values and override sources.

If filesystem protection fails, the default is to stop. The proposed `--allow-unsandboxed` option
requests a one-run exception. It cannot guarantee read-only access. An agent must obtain explicit
user permission first. Offline restrictions still apply.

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

Compare with a pinned baseline or the previous comparable run. Check comparison warnings before
interpreting changes. Excluded findings remain available. Agent exclusions require a reason. A
missing tool, incomplete parse or cancelled step must never be interpreted as a clean run. Numeric
CLI exit codes and the final JSON schema remain subject to integration tests.
