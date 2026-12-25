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

## Desktop features

| Area | Actions |
| --- | --- |
| Checks | Open and detect a project, set a level, choose languages, set paths, choose a profile, set Git scope and changed lines, preview files, set quality gates, review the plan and Doctor, run or cancel a check |
| Results | Filter and sort, compare changes, switch layouts, inspect source, open an editor, review timings, read raw output, copy agent or JSON pages, pin a baseline, manage exclusions |
| Projects | Switch or remove a project, manage project data, map levels, select runners, set trusted paths, define variables, edit local or global profiles, duplicate defaults, edit or inherit presets, compare a draft |
| Tools | Edit a tool, order arguments, test a parser, preview a command, search the catalog, filter by topic and group, select rules in batches, update or restore a catalog, load templates, manage signed packages |
| Settings | Open or clear history, manage storage and limits, set global executables, change appearance and language, cancel jobs, link the CLI, link Skills, compare Git settings, review and send exports, pull and import profiles |

Use the left rail for **Checks**, **Projects**, **Tools**, **History**, **Agents** and **Settings**.
The next panel lists the sections for settings, tools or a configured project. The back arrow
retraces your steps. The path above the page links to its parent.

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

Open **Scope** to choose a profile, languages, paths or Git changes and set quality gates. Expand
**More** to run Doctor first or use an incremental check.

## Reopen a check

**History** groups the latest 100 runs by project folder. Select a row to reopen the report. Counts
include findings before exclusions. A dash means the saved run lacks that detail. The project menu
clears the entire history of that project, including pins and older runs, after confirmation.
