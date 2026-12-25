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

test("every literal UI translation has English and Russian text", async () => {
    const files = new Bun.Glob("*.tsx");
    let count = 0;
    for await (const file of files.scan({ cwd: import.meta.dir, absolute: true })) {
        const source = await Bun.file(file).text();
        const calls = source.match(/\bt\(\s*"/g) ?? [];
        const translations = [...source.matchAll(/\bt\(\s*"([^"]+)"\s*,\s*"([^"]+)"/g)];
        expect(translations.length).toBe(calls.length);
        for (const [, en, ru] of translations) {
            expect(en).toMatch(/[a-zA-Z]/);
            expect(ru).toMatch(/[а-яё]/i);
            count += 1;
        }
    }
    expect(count).toBeGreaterThan(80);
});

import { duplicateFactory } from "./model";
test("factory copies keep existing profiles and presets independent", () => {
    const original = {
        profiles: { python: ["ruff-light"] },
        presets: { "ruff-light": { rules: ["F"] } },
    } as unknown as Settings;
    const first = { ...original, ...duplicateFactory(original, original, "python") };
    first.presets["ruff-light-copy1"].rules.push("E");
    const second = { ...first, ...duplicateFactory(first, original, "python") };
    expect(original.presets["ruff-light"].rules).toEqual(["F"]);
    expect(second.profiles["python-copy2"]).toEqual(["ruff-light-copy2"]);
    expect(second.presets["ruff-light-copy1"].rules).toEqual(["F", "E"]);
});

import { label, warning } from "./labels";
test("runtime labels and combined warnings preserve technical identifiers", () => {
    const ru = translator({ language: "ru" } as Settings);
    const en = translator({ language: "en" } as Settings);
    for (const key of [
        "passed",
        "failed",
        "partial",
        "parse failed",
        "cancelled",
        "skipped",
        "queued",
        "findings",
        "discovery",
        "explicit",
        "cache",
        "database",
        "logs",
        "backups",
    ]) {
        expect(label(key, ru)).toMatch(/[а-яё]/i);
        expect(label(key, en)).toBe(key);
    }
    expect(label("ruff", ru)).toBe("ruff");
    const issue = "F401 missing from catalog 1.2.3 Bun and Cargo may use project settings.";
    expect(warning(issue, en)).toBe(issue);
    expect(warning(issue, ru)).toBe(
        "F401 отсутствует в каталоге 1.2.3 Bun и Cargo могут учитывать настройки проекта.",
    );
});

import { memberships, unstructured } from "./model";
test("editing tools uses actual profile membership without a Python default", () => {
    const settings = {
        profiles: {
            "python-standard": ["ruff-standard"],
            "shell-standard": ["shellcheck-standard"],
            custom: ["shellcheck-alt"],
        },
    } as unknown as Settings;
    expect(memberships(settings, "shellcheck")).toEqual(["shell-standard", "custom"]);
});
test("raw findings remain distinct from successful empty reports", () => {
    const report = {
        tool: "lint",
        status: "findings",
        original: "unparsed diagnostic",
        stderr: "",
        findings: [],
    };
    expect(unstructured(report)).toBe(true);
    expect(unstructured({ ...report, status: "passed" })).toBe(false);
});
