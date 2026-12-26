# Using Burnish

Burnish runs offline code checks on macOS. The desktop and bundled CLI share profiles, a project
queue, diagnostic history and exclusions. Burnish does not install tools or apply fixes.

## First check

1. Install the tools you want to run. Use only trusted tools and projects.
2. Open Burnish and add a project. Check the detected languages in Projects.
3. Choose a level in **Checks**. Select a step in **Execution plan** to inspect its settings.
4. Run the check. Review individual findings or compare with a previous run.

| Language | Light | Standard | Strict |
| --- | --- | --- | --- |
| Python | Basic Ruff rules | Ruff and ty | More Ruff rules and stricter ty |
| Rust | Cargo check | Cargo check and Clippy | Adds Clippy pedantic |
| JavaScript and TypeScript | Bun lint errors | Bun lint with warnings | Adds Bun format check |

Select one or more languages when a project uses multiple toolchains. Set the working directory in a
preset for nested manifests. Cargo requires a current lockfile and locally available dependencies.
Bun and Cargo can read project settings. Review [isolation limits](ISOLATION.md) before use.

## Review before committing

1. In **Checks → Scope**, select **Git changes**, **Staged** or **Since commit**.
2. Select **Preview files** to inspect the Git selection. Tool and language filters apply later.
3. Enable **Compare with base** or choose a quality gate. Review requires isolated settings.
4. Select **Run check**. Select a finding to inspect the code, **Rule** and **Sources**.
5. Select the total time in the status bar to inspect slow steps or pin a compatible baseline.

```text
Git selection → baseline check → current check → comparison → gate result
```

The gate evaluates all active findings before you filter the view. Standard permits five new
warnings. Strict permits none. Both reject new errors by default. See [gate options](CLI.md).

Choose VS Code, Cursor, Zed or IntelliJ IDEA to open a finding. The editor launcher must be
available to Burnish. For another editor, supply a trusted absolute executable path and a JSON
argument list such as `["--goto", "{file}:{line}:{column}"]`. Check the command before confirming.
Burnish starts the editor outside the check sandbox, without a shell. The preference stays on this
machine. If the source changed, rerun the check before opening a location.

Timings include queueing, Git, baseline execution, tool steps, storage and cleanup. The memory peak
covers the Burnish process lifetime and excludes child tools. A reused file count refers only to the
optional incremental Ruff check. Cache sizes alone do not identify cache hits.

## Try a preset

Open **Tools → Presets**. Choose a preset and edit **Rules** and **Execution** in the same form. Use
**Rule catalog** for supported tools. Choose **Impact** to see matching rules, profiles and project
bindings. Catalog counts are estimates. Select a registered project and choose **Test draft** to
check the saved and draft steps with disposable caches. This runs the selected tool twice unless a
version disables it. Burnish shows active counts and up to 20 changes. The trial leaves settings,
history and exclusion counters unchanged. Choose **Apply** to save changes to all profiles that use
this preset. **Discard** restores the saved values.

## Local data

Burnish stores its settings, logs, database and caches under `~/.config/.burnish` by default. The
database includes raw tool output. It can contain source fragments and private paths. Do not publish
it. The optional manual Git workflow uses a dedicated trusted repository and includes only level
mappings, global profiles and presets in `burnish.toml`. Review the file before sending.

## Build on macOS

Install Rust, mise, Python 3 and Xcode with the Metal toolchain. Run these commands from the
repository root.

```sh
mise run app:doctor
mise run start
mise run app:bundle
```

Quit the development window before opening `target/release/Burnish.app`. The bundle contains the
desktop, CLI, agent Skill and example. Both binaries use the workspace version in `Cargo.toml`. The
project defaults work without a local `.env`. Use `BURNISH_HOME` for an isolated test session.

Run `mise run verify` in a terminal that can start sandbox-exec. Integration tests require Ruff, ty,
Bun and a rustup toolchain with Clippy. The release build omits the GPUI test driver.

Run `python3 scripts/test-desktop.py` in a macOS graphical session to test English and Russian. It
builds the debug desktop and CLI, runs Ruff in temporary projects and verifies comparisons, history,
exclusions and cancellation while the CLI holds the queue. It also exercises replay and custom tool
tests in both languages.

## Guides

- [Desktop and shortcuts](DESKTOP.md)
- [CLI and exit codes](CLI.md)
- [Custom tools](TOOLS.md)
- [Parser templates](PARSERS.md)
- [Offline catalogs](CATALOGS.md)

## Move history

Use **Settings → Storage → Database**. Choose a folder without an existing `runs.sqlite`. Finish all
checks before confirming. Burnish verifies the new copy before switching and keeps the original. If
an external database is unavailable, reconnect the volume. Burnish will not create a replacement.

## Release builds

A stable X.Y.Z tag builds the Apple Silicon app. The workflow verifies both binaries, the ad hoc
signature and the disk image. It publishes the DMG with the matching changelog entry. The tap
workflow reads the uploaded SHA-256 digest and updates the cask using a dedicated write deploy key
stored as HOMEBREW_TAP_SSH_KEY. To retry only the tap update, run Update Homebrew tap with the
latest published version. The cask removes com.apple.quarantine from Burnish.app after installation.
This skips the normal quarantine prompt. It does not notarize the app.
