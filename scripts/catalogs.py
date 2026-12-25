"""Collect rule metadata from installed tools. Review the diff before committing."""

import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "crates" / "core" / "packs"


def command(*args):
    return subprocess.check_output(args, text=True)


def write(tool, version, rows):
    output = ROOT / (tool + ".json")
    data = dict(
        schema=1,
        version="1.0.0",
        tool=tool,
        upstream=version.strip(),
        rules=sorted(rows, key=lambda row: row["code"]),
    )
    output.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    print(tool, len(data["rules"]))


write(
    "ruff",
    command("ruff", "--version"),
    [
        dict(
            code=r["code"] or r["name"],
            group=r["linter"] or r["category"],
            en=r["summary"],
            preview=r["preview"],
            url="https://docs.astral.sh/ruff/rules/" + r["name"] + "/",
        )
        for r in json.loads(command("ruff", "rule", "--all", "--output-format", "json"))
    ],
)
write(
    "ty",
    command("ty", "--version"),
    [
        dict(
            code=r["name"],
            group=r["default_level"],
            en=r["summary"],
            preview=r["status"]["type"] == "preview",
            url="https://docs.astral.sh/ty/reference/rules/#" + r["name"],
        )
        for r in json.loads(command("ty", "explain", "rule", "--output-format", "json"))
    ],
)
lints = command("clippy-driver", "-W", "help")
groups = {}
for name, entries in re.findall(r"^ +clippy::([\w-]+) +(clippy::.+)$", lints, re.M):
    for code in re.findall(r"clippy::([\w-]+)", entries):
        groups[code] = name
write(
    "clippy",
    command("clippy-driver", "--version"),
    [
        dict(
            code=code.replace("-", "_"),
            group=groups.get(code, level),
            en=desc,
            preview=False,
            url="https://rust-lang.github.io/rust-clippy/master/index.html#"
            + code.replace("-", "_"),
        )
        for code, level, desc in re.findall(
            r"^ +clippy::([\w-]+) +(allow|warn|deny|forbid) +(.+)$", lints, re.M
        )
    ],
)
