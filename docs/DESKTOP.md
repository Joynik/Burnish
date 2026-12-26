# Burnish desktop for macOS

## Try a check

1. Open **Burnish** and select **Check example**. The Python example uses Ruff and ty.
2. Select **Standard** and run the check.
3. Search for `delivery_fee`, select a finding and resize the inspector.

```text
Choose a project → Run check → Filter diagnostics → Inspect the source
```

## Shortcuts

| Shortcut | Action |
| --- | --- |
| ⌘[ | Return to the previous page |
| ⌘O | Choose a trusted folder |
| ⌘Return | Run the selected level |
| ⌘F | Search the report |
| ⌘J, then ↑ or ↓ | Focus results and inspect rows |
| ⇧⌘L | Switch between English and Russian |
| ⇧⌘D | Switch between light and dark themes |

## Local data

The desktop and its bundled CLI share `~/.config/.burnish/`. Set `BURNISH_HOME` to an absolute
directory to isolate a session. Only one desktop instance can use each directory.

Only check projects you trust. Burnish uses installed tools and the
[isolation policy](ISOLATION.md). Selecting a different level clears the current report. Opening a
finding requires your editor's command-line launcher. Use the packaged app to manage CLI and Skill
links. Existing links owned by another installation stay in place.

## Find your way around

The left rail switches sections. A second sidebar lists settings, tools or project sections. Use the
back arrow to retrace your steps or the breadcrumb to open the parent section.

| Section | What you can do |
| --- | --- |
| Checks | Preview the plan, choose a scope, run Doctor, check code and review results |
| Projects | Find a folder, reopen a check and configure project-specific settings |
| Tools | Edit presets, profiles, levels, tool definitions, parsers and rule catalogs |
| History | Reopen saved reports or clear one project’s history |
| Agents | Monitor or cancel jobs and manage CLI and Skill links |
| Settings | Change appearance, executables, storage limits and the Git repository |

## Prepare a check

Open a trusted folder. Choose **Light**, **Standard** or **Strict**. The plan shows each tool,
preset and profile. Select a step to inspect its settings. **Recent** lists previously checked
projects still in your project list. Select the last check below the plan to reopen it.

Open **Scope** to choose a profile, languages, paths or Git changes and set quality gates. Expand
**More** to control Doctor and incremental checks. In **Files and folders**, choose **Add paths…**
to select multiple items, including names with commas. Remove a path with ×. An empty selection
blocks the check. Select **Entire project** to check everything. Use **Preview files** to inspect a
Git selection. See [the walkthrough](GUIDE.md#review-before-committing).

Select **Run Doctor** in the execution plan. Each step shows its own status. Use **Details** to
inspect the command and diagnostics. After correcting a missing path, select **Refresh Doctor**.

## Profiles and levels

Expand a language in **Tools → Profiles** to see the checks in execution order. Select the pencil to
edit a profile, or **+ Profile** to start one. Give it a name, add steps and select **Save**.
Collapsing a language keeps the open draft. Closing the editor discards unsaved edits.

| Section under Tools | Effect |
| --- | --- |
| Profiles | Edit the ordered list of presets. Arrows show the order of execution. |
| Levels | Assign a profile to a language and level. Each choice saves immediately. |
| Factory profiles | Copy a built-in profile and its presets without changing the original. |

Copies appear in **Profiles**. Assign one in **Levels** to use it by default. For one project, open
the gear in **Projects** and use its **Profiles** and **Levels** sections. Choose the dash in a
project level to inherit the global assignment.

## Executable paths

Open **Settings → Executables**. Expand a checker or launcher to edit its path. Enter a trusted
absolute path, select **Save** and confirm. **Reset path** removes the manual override after
confirmation. **Detect** repeats automatic discovery. Project paths take priority.

## Agent links

Open **Agents** in the bundled app. **Skill scope** selects your home directory or one project for
the Skill links. The CLI link always uses `~/.local/bin/burnish`.

Select the link icon to create a link or the unlink icon to remove one. Check the destination before
confirming. **Path occupied** means another file or link already uses that location. Burnish leaves
it in place. A broken link to this installation can still be removed.

**Running checks** lists desktop and CLI jobs. Use the stop button on a row to cancel that job.

## Find a project

Search **Projects** by folder path, language or the tools from the last check. Click the last check
heading to reverse the order. Unchecked projects stay at the end. Select a folder to open it, the
gear to configure it, or the menu to reopen its last check or remove it from the list. Removal also
discards project overrides. Burnish asks before removing them.

**Project data** shows run and exclusion counts and cache usage. You can revoke only agent
exclusions or delete the project's history, pinned baselines, exclusions and caches together. The
latter keeps source files and project settings. Check the path in the dialog before confirming.
Escape cancels the action.

## Custom tools

New tools start without trust. Saving one creates a preset and leaves profiles unchanged. For a new
trusted tool, the confirmation names the standard profile that will receive its preset. You can also
add a saved preset manually in **Profiles**.

## Appearance

The toolbar shows the current language and theme. Open **Settings → Appearance** to change either.
Select the light or dark accent to edit that theme independently. Drag the hue, saturation and
brightness sliders or enter a six-digit HEX color. Preview the result before choosing **Apply**.
**Cancel** discards the draft. **Reset** restores the default accent (`#F77440`) for the selected
theme after you apply it.

Burnish saves both colors in `accents.json` in its data directory. It adjusts text, hover, pressed,
focus and selection colors automatically. Diagnostic severity colors stay independent of the accent.

## Review results

Select a tool or severity above the results to filter findings. **For agent** opens a report with
the current filters. Use **Report** for raw output or JSON. In **Table**, open **More options** to
show severity and status alongside the four default columns.

The table sizes columns from their headers and a sample of up to 256 filtered findings. Drag a
divider to adjust it or double-click to fit its contents. The table recalculates widths when the
panel, language or filter changes. The list and table render visible rows on demand. They keep the
complete run in memory. Select the elapsed time for timings and baseline actions.

The inspector opens below results in narrow windows and on the right in wide ones. Drag the divider
to resize it. The layout button remembers your choice for each width during the session.

The inspector follows the filtered list. Use its arrows to move between findings. Burnish highlights
the reported line and underlines the name starting at the reported column when possible. Expand
**Rule** for available help and **Sources** for the profile, preset and version. If the source has
changed, run the check again before opening the location in your editor.

The status bar shows the current step during a check and up to three tools after it finishes. A
green check means the tool completed. It can still have findings. Select the total time for details.
Total duration includes work outside individual tools, such as setup and storage.

## Reopen a check

**History** groups the latest 100 runs by project folder. Select a row to reopen the report. Counts
include findings before exclusions. A dash means the saved run lacks that detail. The project menu
clears the entire history of that project, including pins and older runs, after confirmation.

## Replay a check

1. In **History**, select the circular arrow beside a run. The row still opens the saved report.
2. Choose **Current** or **Saved**. The inspector shows differences for the selected mode.
3. Select **Details**. Expand a changed rules row to see added and removed codes.
4. Select **Run** to create a separate report. The original report and settings stay intact.

```text
History → Replay → Details → Run
```

**Saved** uses the recorded profile and presets once. Older reports without a snapshot only support
**Current**. Both modes check current files or the current Git selection. They use installed
programs, current project configuration and current permissions. Review changed custom commands
before confirming. Burnish never restores trust from history.

Rule counts describe catalog matches when available. Without a catalog, the table compares
selectors. A leading `!` marks an ignored selector. An asterisk beside a Git revision indicates
local changes. Matching settings do not guarantee identical files or findings.
