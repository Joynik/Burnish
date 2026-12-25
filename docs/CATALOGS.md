# Local catalogs

Burnish includes rule identifiers and official English diagnostic summaries extracted from the
installed [Ruff](https://github.com/astral-sh/ruff), [ty](https://github.com/astral-sh/ty) and
[Clippy](https://github.com/rust-lang/rust-clippy) command-line tools. The catalog records the tool
version. The rule list can differ from your local version.

Use Tools → Presets to search by code, summary or group. Preview rules require the Ruff preview
toggle. Russian descriptions fall back to the upstream text when a translation is unavailable. The
editor accepts trusted local catalog JSON. It checks the schema and IDs before replacement. It
retains one previous revision. It does not verify a publisher signature or download updates.

Cargo runs offline with a frozen lockfile and an isolated Cargo home. Dependencies missing from that
environment cause a failed check. Cargo and Clippy can still read repository build settings. Only
run checks on trusted projects.

The built-in Russian summaries cover all 164 ty rules, 980 Ruff rules and 841 Clippy rules. Open the
information control for the English description and documentation URL. The catalog keeps
translations only while the rule ID and source description match. An updated pack can include its
own `ru` field for any rule.
