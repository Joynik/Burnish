# Diagnostic parser templates

Use the parser sample field to check a mapping before running the tool. Select stdout by default or
set the tool field `stream` to `stderr`. Original output remains available in both cases.

## JSON

For this sample

```json
{"issues":[{"location":{"path":"app.py","row":7},"id":"E01","text":"Missing name","level":"high"}]}
```

put this object in the tool's `parser` field.

```json
{
    "format": "json",
    "records": "issues",
    "fields": {
        "file": "location.path",
        "line": "location.row",
        "rule": "id",
        "message": "text",
        "severity": "level"
    },
    "severity": {"high": "error"}
}
```

Omit `records` for a top-level array. Dot-separated fields accept numeric array indexes. Each record
needs a nonempty message. Default field names are file, line, column, rule, message and severity.
Use `jsonl` for one object per line.

## Regular expressions

For `app.py:7: Missing name`, use named captures in a JSON string.

```json
{"format":"regex","pattern":"^(?P<file>.+):(?P<line>[0-9]+): (?P<message>.+)$"}
```

Each nonempty line must match. Mixed valid and invalid records produce a partial report. A
completely unreadable report fails parsing. Use `sarif` for SARIF results with physical locations.
Use `text` for unstructured output. Text has no per-finding filters or comparison data.
