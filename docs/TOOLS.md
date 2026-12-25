# Tool definitions

Choose Tools → Tool editor. Start with a template or give a tool a unique lowercase ID. Use letters,
digits and underscores. Each argument occupies one row. Burnish passes the arguments directly to the
executable. Shell quoting, pipes and redirects have no special meaning.

## Check scope

- `native` passes selected paths through a standalone `{target}` argument.
- `filter` runs the whole command and filters structured diagnostics by file or directory. Every
  finding needs a file path. Original output still contains the full stream.
- `project` rejects partial checks. Use it for whole-project text tools such as the tsc template.

Older definitions with a standalone `{target}` use `native`. Others use `project`.

## Example

This definition uses a locally installed MyPy. Check the executable path before trusting it. Use the
editor to import JSON, inspect the arguments and confirm trust. Saving a tool adds it to the
Standard profile for its language. Adjust the profile order under Tools → Profiles.

```json
{
    "executable": "mypy",
    "args": ["--cache-dir", "{cache}", "{target}"],
    "parser": { "format": "text" },
    "findings": [1],
    "trusted": false
}
```

Use an absolute executable path to select an existing environment. The project path overrides the
global path. Burnish does not install dependencies or activate shell profiles. Check the effective
configuration before running. Templates may require changes for your installed version.

## Variables

The standalone argument `{target}` expands to the selected paths or the step directory. Other
substitutions include `{project}`, `{profile}`, `{venv}`, `{python}`, `{temp}` and `{cache}`. For a
generated file, specify `config` as text and `extension` as toml, json or yaml. Pass `{config}` to
the tool. Use `variables` for additional string substitutions. Never store secrets.

The `findings` array lists nonzero exit codes that indicate diagnostics. Other nonzero codes signal
execution failure. Use [parser templates](PARSERS.md) for structured results.

## Environment runners

Choose Direct, uv or mise in Projects → Project overrides. The launcher receives an absolute tool
path. Use the information button on Checks to review discovered project executables. Confirm a
trusted path before selecting it. Set global launcher paths in Tools if necessary.

Burnish requests offline mode and disables environment synchronization for uv and automatic
installation for mise. The sandbox still enforces the write and network restrictions. Shell profiles
and user-level mise state may be unavailable. Use a direct path if a runner needs that state.

## Test a draft

Use Test command in isolation to select a registered project and optional relative path. Review the
command and confirm trust. The test runs directly with a disposable cache and a 30-second timeout.
It does not save the command or add a run to history. Editing the executable, arguments or advanced
configuration clears trust.
