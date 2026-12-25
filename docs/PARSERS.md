# Diagnostic parser templates

Design preview. These are illustrative fixtures for the proposed editor.

A parser converts tool output into diagnostics for Human, Compact and JSON views. Original output
remains available. Choose stdout, stderr or a designated temporary report file.

## Select a template

| Template | Record source |
| --- | --- |
| JSON array | Each element of the root array |
| JSON object | An array under a selected field |
| JSON Lines | One JSON object per line |
| Regex | Named captures from bounded text matches |
| SARIF | Results grouped by run |
| Plain text | Raw text without guaranteed diagnostic fields |

## Map a sample

Paste a synthetic sample into the editor.

```json
{"diagnostics":[{"filename":"src/main.py","location":{"row":42,"column":5},"code":"E102","message":"Unknown variable","severity":"notice"}]}
```

Select the record array, map nested fields and normalize severity.

```toml
[parser]
format = "json"
records = "diagnostics"

[parser.fields]
file = "filename"
line = "location.row"
column = "location.column"
message = "message"
rule = "code"
severity = "severity"

[parser.severity]
notice = "info"
warning = "warning"
error = "error"
```

The expected compact preview is shown below.

```text
src/main.py:42:5 info E102 Unknown variable
```

Normalize paths relative to the project. Declare coordinate bases for each tool. Keep unknown values
visible and retain the original severity. Never invent a file, location or rule. Only offer
operations supported by the available fields.

## Validate a parser

1. Test a valid report, a valid empty report and multiple records.
2. Include malformed input, mixed valid and invalid records, unknown severity and missing fields.
3. Verify the distinction between findings, execution failure and an unsupported output version.
4. Save sanitized samples and expected diagnostics with the definition.

Report partial results when only some records decode. Report a parse failure when the expected
structure is absent. Never convert an invalid report into zero findings. Use bounded input sizes and
declarative mappings. Templates cannot execute scripts.

See [tool definitions](TOOLS.md) and [result commands](CLI.md).
