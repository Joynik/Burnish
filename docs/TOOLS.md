# Tool definitions

Choose Tools → Tool editor. Start with a template or give a tool a unique lowercase ID. Use letters,
digits and underscores. Each argument occupies one row. Burnish passes the arguments directly to the
executable. Shell quoting, pipes and redirects have no special meaning.

The form and JSON update each other. **Hide JSON** keeps your draft, including incomplete edits.
Correct invalid JSON to resume editing the form, testing or saving. Pasting a definition clears
trust. The copy button exports an untrusted tool definition without the editor's ID and language.

## Check scope

- `native` passes selected paths through a standalone `{target}` argument.
- `filter` runs the whole command and filters structured diagnostics by file or directory. Every
  finding needs a file path. Original output still contains the full stream.
- `project` rejects partial checks. Use it for whole-project text tools such as the tsc template.

Older definitions with a standalone `{target}` use `native`. Others use `project`.

## Example

This definition uses a locally installed MyPy. Check the executable path before trusting it. Use the
editor to paste JSON and inspect the arguments. Confirm trust to add a new tool to its language's
Standard profile when saving. Adjust the profile order under Tools → Profiles.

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

Open the gear in **Projects**. Choose **Direct**, **uv** or **mise** for each tool, then select
**Save languages and tools**. The launcher receives an absolute tool path. In the execution plan,
open **Details** and select **Use for project** to confirm a discovered path. Change global launcher
paths under [Settings → Executables](DESKTOP.md#executable-paths).

Burnish requests offline mode and disables environment synchronization for uv and automatic
installation for mise. The sandbox still enforces the write and network restrictions. Shell profiles
and user-level mise state may be unavailable. Use a direct path if a runner needs that state.

If Doctor is slow with uv, check whether the project needs the runner. Outside a Python project, uv
can spend most of the version probe locating Python, even for Ruff. Burnish starts the runner again
for the check. Choose **Direct** only if the tool works without the runner's environment.

## Test a draft

Use Test command in isolation to select a registered project and optional relative path. Review the
command and confirm trust. The test runs directly with a disposable cache and a 30-second timeout.
It does not save the command or add a run to history. Editing the executable, arguments or advanced
configuration clears trust.

## Saved tests

In Tools → Tool editor, select a custom tool or enter its ID. Open **Tests**. Burnish uses the
current draft, even if the tool has never been trusted or saved.

1. Choose **New test**. For an empty JSON suite you can also add six editable examples.
2. Paste the output into stdout or stderr. Set the exit code or choose Timeout.
3. Use **Fields** or **JSON** to set the expected status. Optionally check the finding count and the
   first finding’s rule and severity. Leave a field empty to ignore it.
4. Choose **Check** to try the draft or **Save test** to keep it. Use **Check all** after changing
   the parser. The inspector highlights each mismatch.

Tests use the tool’s stream, exit codes and parser before project path filtering. They never start
the command, grant trust, change a profile or add a history entry. A simulated timeout is immediate.

To capture real output, confirm **Test command** once and choose **Create test from result**. Review
both streams for sensitive data and verify the proposed expectations before saving. Only this live
command needs permission to run.

Burnish stores up to 256 tests per tool in `~/.config/.burnish/tool-tests/<id>.json` (8 MiB per
file). A different ID opens a separate set. Samples stay local and outside exported tool
definitions.
