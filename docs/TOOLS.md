# Tool definitions

Choose Tools → Tool editor. Start with a template or give a tool a unique lowercase ID. Use letters,
digits and underscores. Each argument occupies one row. Burnish passes the arguments directly to the
executable. Shell quoting, pipes and redirects have no special meaning.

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
