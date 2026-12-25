import { expect, test } from "bun:test";

import { filterRows, type Run, type Settings, translator } from "./model";
test("filters intersect by tool severity and text", () => {
    const run = {
        reports: [
            {
                findings: [
                    {
                        code: "F821",
                        file: "x.py",
                        severity: "error",
                        tool: "ruff",
                        message: "name",
                    },
                    {
                        code: "F401",
                        file: "x.py",
                        severity: "warning",
                        tool: "ruff",
                        message: "import",
                    },
                ],
            },
        ],
    } as Run;
    expect(filterRows(run, "ruff", "error", "F82")).toHaveLength(1);
    expect(filterRows(run, "ty", "error", "")).toHaveLength(0);
    expect(filterRows(run, "", "warning", "name")).toHaveLength(0);
});
test("UI language switches without changing keys", () => {
    for (const language of ["en", "ru"]) {
        expect(translator({ language } as Settings)("Tools", "Инструменты")).toBe(
            language === "en" ? "Tools" : "Инструменты",
        );
    }
});
import { templates } from "./templates";
test("bundled templates avoid fix and write switches", () => {
    expect(Object.keys(templates)).toHaveLength(13);
    for (const [, exe, args] of Object.values(templates)) {
        expect(exe.length).toBeGreaterThan(0);
        expect(args.some((v) => ["--fix", "--write", "--apply"].includes(v))).toBe(false);
    }
    expect(templates.bunfmt[2]).toContain("--check");
    expect(templates.bunlint[2]).toContain("--no-script");
});
