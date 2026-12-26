# Changelog

## Unreleased

## 0.4.1 — 2026-12-26

This build brings check replay, offline tool tests and faster Doctor checks to macOS. See the
[full list of changes in 0.4.0](https://github.com/Joynik/Burnish/blob/0.4.0/CHANGELOG.md).

### Fixed

- Bundle SQLite with the desktop and CLI so both work on macOS versions whose system SQLite lacks
  functions required by Burnish.

## 0.4.0 — 2026-12-26

### Added

- Save custom tool output as a test. Check one sample or a full set offline and compare the expected
  result with the parser output in the tool editor.
- Replay a check from History or the CLI with current settings or a one-time copy of its saved
  presets. Review environment differences and expand rule changes before running.

### Changed

- Group profiles, levels and factory profiles by language. Expand one executable to edit its path.
  Agents shows the current link state and offers only the applicable action for each destination.
- Keep the filename and coordinates visible when shortening long folder paths in the inspector.
  Hover to read the full path. Give unsaved test changes explicit Keep editing and Discard changes
  actions.
- Synchronize the tool form and collapsible JSON editor. Keep incomplete JSON intact and block
  execution until it is valid. Edits never grant trust.
- Show project data totals and agent exclusions. Require an explicit destructive action in a modal
  dialog before deleting data, settings, exclusions or saved tests.
- Dock the resizable finding inspector below results in narrow windows. Remember manual placement
  separately for narrow and wide windows during the session.
- Run Doctor from the execution plan and inspect each step independently. An unavailable tool no
  longer hides diagnostics for the remaining steps.
- Select files and folders explicitly, including paths with commas from the system picker. Empty
  selections cannot start a project-wide check.
- Speed up repeated desktop and CLI checks by reusing stable Doctor probes. Run Doctor manually to
  check tool versions and rule coverage again.

### Fixed

- Restore quality limits and required tools after replay. Cancel pending command confirmation when
  closing the replay panel.
- Preserve tool drafts when returning from tests and keep trust when formatting unchanged JSON. Open
  the selected tool from packages and suggest a profile for a new ID using the original profile or
  template language.
- Show severity differences even when translations match. Highlight direct and managed project
  runners consistently.
- Keep replay previews from locking an active check's cache. Ask for review when a custom program or
  launcher is replaced, even if its size and modification time match.
- Stop queued checks if their project path now points elsewhere. Show only matching Git steps in the
  desktop plan and Doctor, including staged checks.
- Stop queued checks when command settings change. Prevent stale desktop edits from restoring
  revoked trust. Refresh clean-file results after replacing the Ruff executable.
- Preserve quality limits in replay history, respect CLI output budgets and resolve snapshot names
  that start with a dash. Skip unrelated history pages when comparing checks.
- Confirm before discarding an edited tool test on quit or project change. Preserve forms when
  selecting their active tab. Ask before resetting a manual executable path.
- Route the run shortcut to the open replay. Ignore outdated plans and package comparisons. Restore
  Git export feedback and clarify filtered results, labels and keyboard focus.
- Improve the contrast of warnings, errors and success messages on both desktop themes.

## 0.3.0 — 2026-12-26

### Added

- Review findings in the [native GPUI desktop](docs/DESKTOP.md) using a list or a sortable table.
  The desktop and bundled CLI share settings and history in `~/.config/.burnish/`.

### Changed

- Track the current check step and inspect individual timings from the status bar.
- Edit rule selection and execution options in separate sections of the preset form.
- Search saved projects by path, language or last tool and sort by the latest run.
- Inspect the reported token, navigate filtered findings and expand rules or sources on demand.
- Review the selected project’s check plan and latest run before starting a new check.
- Group recent checks by project with run times, severity counts and one menu for clearing history.
- Choose a scope, profile and languages in one form. Review Git options only for Git selections.
- Switch tools above a four-column table. Add severity or status from the menu. Open the agent
  report directly with the current filters, or use Report for JSON and raw output.
- Navigate GPUI settings and tools in place and return to the previous page with ⌘[.
- Show the selected check mode, language and theme. Customize each GPUI theme's accent with sliders
  or a HEX value. Preview changes or restore the default accent (`#F77440`).
- Fit diagnostic columns to the available width. Match desktop searches by location and sort errors
  before warnings and informational findings.

### Fixed

- Show queue cancellation in Russian and distinguish it from a check failure.
- Report incomplete Cargo and Clippy diagnostics when a compiler message lacks a valid level.
- Keep catalog arrows together, align profile actions and preserve other executable drafts on save.
- Discard obsolete plans on project or mode changes. Confirm the exact custom editor command.
- Reject stale exclusion edits and prevent text-only diagnostics from acting as a clean baseline.
- Respect the Bun warning threshold, CLI output limit and Ruff cache quota.
- Count severity changes in comparisons and report interrupted ty checks as failures.
- Protect project files during job cleanup and planning. Publish new cache directories atomically.
- Retain incomplete preset drafts and keep untrusted tools out of default profiles.
- Cancel the exact queued check without repeatedly reading the job list.
- Recover the queue after interrupted registration and validate storage before Git previews.
- Restore the saved check level, show the draft project path and keep selections visible when
  switching result views.

## 0.2.0 — 2026-12-25

### Added

- Review changed files against Git with `--review`, enforce quality gates, and inspect numbered
  diagnostics with `--format agent` and `burnish finding`.
- Choose Git scope, preview files, inspect results, open a local editor, and compare timings on
  desktop.
- Preview a preset draft, compare its diagnostics on a selected project, then save or discard it.
- Opt in to incremental clean-file reuse for isolated Ruff checks with `--incremental`.

### Changed

- Use the same filters in the desktop and CLI. Load large results one page at a time.
- Open individual findings and severity-sorted pages faster. Load full tool output on demand.
- Upgrade local history to schema 4 on first use. Back up history before upgrading if you plan to
  return to 0.1.0. Older versions cannot open the upgraded database.

### Fixed

- Check Git line ranges without color interference and reject unreadable patches. Use the index for
  staged checks while keeping project variables and filtering tools before comparison.
- Preserve build errors, raw output and copied Bun thresholds. Validate command variables in Doctor.
- Serialize history writes, align named and automatic comparisons and hide unavailable views.
- Allow individual selection of ty preview rules.

## 0.1.0 — 2026-12-25

### Added

- Use the flame and check icon in the desktop header and Dock.
- Check Git changes and staged snapshots, compare named runs, bound CLI output by bytes and inspect
  capabilities and localized rule descriptions offline.
- Report catalog coverage, distinguish ambiguous findings, review exclusion activity and show tool
  timing. Migrate history to indexed summaries with separate output streams.
- Give Burnish a new app icon. Show tool discovery results, explain storage paths and group catalog
  rules by topic. Highlight the current preset and Skill installation scope.
- Select multiple languages per check and restrict Bun to TypeScript or JavaScript files.
- Group launch options, simplify result filters and show relative storage usage. Add keyboard
  confirmation dialogs, contextual help and named accent swatches in both themes.
- Verify signed offline updates for catalogs, translations, tools and parsers with rollback.
- Run isolated Ruff checks with three levels, scoped paths and Compact, JSON or Original output.
- Resolve named profiles from TOML, inspect plans with explain and record checks in SQLite.
- Choose projects, run checks and inspect history in a bilingual Tauri desktop with two result
  layouts.
- Build ordered profiles and test JSON, JSON Lines, regex and SARIF mappings against samples.
- Check Python and Rust projects with ty, Cargo and Clippy. Browse local rule catalogs.
- Pin comparable runs, page through stored findings and review project exclusions by author.
- Queue checks per project, cancel jobs and install optional CLI and Skill links.
- Start from tool templates and review portable settings before manual Git synchronization.
- Inspect per-project overrides, inherit rule sets and limit external caches and history.
- Run Bun lint and formatting checks, reuse cached Cargo dependencies and report CLI errors as JSON.
- Edit project profiles, filter rule groups and confirm cleanup actions inside the desktop.
- Detect nested Tauri manifests, review local tool paths and copy factory profiles independently.
- Inspect installed versions and catalog differences, and distinguish skipped and cancelled steps.
- Page through desktop findings, filter CLI changes and review directory exclusions.
- Choose direct, uv or mise execution per project and tool.
- Read all 1,985 Russian rule explanations offline and inspect the corresponding upstream text.
- Preview project cache usage, reset local results and revoke agent exclusions separately.
- Recover abandoned temporary workspaces on the next check without removing active directories.
- Test reviewed tool drafts in an isolated workspace before saving them.
- Copy and verify the history database before switching locations. Keep the original for recovery.
- Show whether portable profiles differ from the local Git copy without polling the remote.
- Edit command variables at global and project scope and unregister projects without deleting files.
- Preview rule additions, removals and changes before manually activating a local catalog.
- Resolve rustfmt from the installed default Rust toolchain in an isolated home.
- Localize runtime labels and warnings and keep keyboard focus inside the configuration dialog.

### Fixed

- Keep results tied to the selected project and refresh them after exclusion or history changes.
- Use the same Compact and JSON output in both clients. Keep comparison filters in Human view.
- Preserve profile mappings and show inherited rules. Report missing mappings and unsafe
  comparisons.
- Protect active checks during database moves and count only Burnish-owned cache and temporary data.
- Preserve diagnostic paths, numeric rule codes and execution warnings across tools.
- Retain diagnostics from failed Rust builds and return exit code 2 even after filtering. JSON
  separates the selected status, full run status and process exit code.
- Protect history and settings writes during database relocation.
- Set the scope of custom tools and reject unsupported partial checks.
- Keep separate baselines for different profiles and paths. Explain unavailable pinning.
