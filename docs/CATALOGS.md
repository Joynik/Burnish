# Local catalogs

Burnish includes rule identifiers and official English diagnostic summaries extracted from the
installed [Ruff](https://github.com/astral-sh/ruff), [ty](https://github.com/astral-sh/ty) and
[Clippy](https://github.com/rust-lang/rust-clippy) command-line tools. The catalog records the tool
version. The rule list can differ from your local version.

Use Tools → Presets to search by code, summary or group. Preview rules require the Ruff preview
toggle. Catalogs include Russian summaries for all 164 ty rules, 980 Ruff rules and 841 Clippy
rules. Open the information control for the original explanation and documentation link.

## Filter rules

Use Topic for a cross-tool category, Selection for rule state, and the last list for the tool's own
group or ty severity. Filters combine with the search field. Topics use a local keyword mapping over
the rule code, English text and upstream group. They can overlap. For example, F401 belongs to both
imports and unused code. Unmatched rules remain under Other. Changing the interface language does
not change the matches.

## Offline updates

1. Verify the publisher's public key through a trusted channel. Place its PEM file in
   `~/.config/.burnish/publishers/<issuer>.pem` or under the configured Burnish home. Anyone holding
   the corresponding private key can sign updates for any supported package.
2. Open the catalog or tool editor. Paste a signed package. Check its publisher and version.
3. Review the changes before applying them. A tool or parser loads into an editable draft. Confirm
   command permissions separately. Imported tools start without execution permission.
4. Roll back to the previous revision if needed. This does not undo saved edits to profiles.

Burnish checks signatures again when reading packages. A locale must match the active catalog's
version, upstream version and rule IDs. A new catalog must provide Russian text for new or changed
rules. Burnish can reuse translations when the English explanation and rule ID still match.

## Cargo

Cargo runs offline with a frozen lockfile and an isolated Cargo home. Missing dependencies cause a
failed check. Cargo and Clippy can still read repository build settings. Use trusted projects.
