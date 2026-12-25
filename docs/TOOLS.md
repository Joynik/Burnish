# Tool definitions

Design preview. The editor and import format are planned. Examples illustrate the model.

## Build a tool

1. Choose a stable ID, display name, supported languages and executable.
2. Select a direct launch or a runner such as uv, mise or Cargo.
3. Add ordered arguments and enable the ones needed by the preset.
4. Define environment variables, working directory, configuration and cache paths.
5. Select a [parser](PARSERS.md) and classify the documented exit codes.
6. Test saved samples first. Review the resolved command before a protected live test.

```text
Tool → named preset → ordered profile step → project or language level
```

A preset can copy another preset or inherit one level. A copy stays independent. A profile controls
step order, timeout, enabled state and continuation after findings or errors. Use each tool once per
profile in the initial design.

## Parameters and paths

Use toggles for flags, lists for choices, numeric fields for limits and path pickers for files and
directories. Support repeated values, optional arguments and custom variables at global, project and
tool scope. Preview the final argument list without executing it through a shell.

| Variable | Meaning |
| --- | --- |
| `{project}` | Project root |
| `{target}` | Selected file or directory |
| `{config}` | Generated run configuration |
| `{cache}` | Tool cache outside the project |
| `{temp}` | Temporary run directory |
| `{python}` | Selected interpreter |
| `{venv}` | Virtual environment |
| `{profile}` | Selected profile name |

For example, a Ruff preset might render the following argument list.

```json
["check", "--config", "{config}", "--cache-dir", "{cache}", "--output-format", "json", "{target}"]
```

Validate values against declared types. Preserve paths with spaces as single arguments. Render TOML,
JSON or YAML templates into the run directory. Keep project files unchanged. Burnish mode supplies
the rules. Project mode uses native tool configuration. Inspect compatibility warnings and the
selected executable before launch.

## Sharing

Export a definition with its parser, examples and required templates. Remove machine-specific paths,
secrets and private output. Imported commands need review before first execution. A template does
not install the external tool. Checks require locally available dependencies.
