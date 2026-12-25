# Burnish GPUI for macOS

Run the native desktop alongside Tauri on macOS. Both clients call the same Rust engine. The GPUI
client uses a separate Cargo workspace and a separate local history.

## Run both applications

Run `mise run app:compare` from the repository root. Open both applications in
`src-gpui/target/comparison/`. The build uses local ad hoc signatures.

1. Open **Burnish GPUI** and select **Check example**.
2. In **Burnish**, add the **Example** folder beside the applications.
3. Select **Standard** in both windows and compare the reports. The Python example uses Ruff and ty.
4. Search for `delivery_fee`, select a result and resize the inspector.

```text
Choose a project → Run check → Filter diagnostics → Inspect the source
```

For development, run `mise run start` and `mise run start:gpui` in separate terminals. Use
`mise run test:gpui` for the native desktop tests. The release build omits the GPUI driver.

| Shortcut | Action |
| --- | --- |
| ⌘[ | Return to the previous page |
| ⌘O | Choose a trusted folder |
| ⌘Return | Run the selected level |
| ⌘F | Search the report |
| ⌘J, then ↑ or ↓ | Focus results and inspect rows |
| ⇧⌘L | Switch between English and Russian |
| ⇧⌘D | Switch between light and dark themes |

GPUI and its bundled CLI store their data under `~/.config/.burnish-gpui/`. Set `BURNISH_GPUI_HOME`
to a separate absolute directory to override this location. Only one GPUI instance can use each
directory. The Tauri app keeps its usual settings and history.

Only check projects you trust. GPUI uses installed tools and the existing
[isolation policy](../docs/ISOLATION.md). Selecting a different level clears the current report.
Opening a finding in an editor requires that editor's command-line launcher.

The two apps offer the same system link names. An existing link owned by another installation stays
in place. For comparison, invoke either CLI directly from its app's `Contents/MacOS/burnish`. Only
the packaged app manages CLI and Skill links. GPUI does not import Tauri data automatically.

## Desktop features

Each row groups ten actions for comparing the clients. Some controls have different locations.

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
**Cancel** discards the draft. **Reset** restores the logo red (`#F43206`) for the selected theme
after you apply it.

GPUI uses your previous palette selection until you save custom colors in `accents.json` in its data
directory. It adjusts text, hover, pressed, focus and selection colors automatically. Diagnostic
severity colors stay independent of the accent.

Select **Table** for sortable columns. The table sizes columns from their headers and a sample of up
to 256 filtered findings. Drag a divider to adjust it or double-click to fit its contents. The table
recalculates widths when the panel, language or filter changes. The list and table render visible
rows on demand. They keep the complete run in memory. Select the elapsed time for timings and
baseline actions. Open **Scope** for Git, incremental checks, quality gates and Doctor.
