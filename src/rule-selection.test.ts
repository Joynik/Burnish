import { expect, test } from "bun:test";

import type { Preset } from "./model";
import { selection } from "./rule-selection";

const preset = (rules: string[], ignore: string[] = []) =>
    ({ rules, ignore, preview: true }) as Preset;
const rule = { code: "F401", group: "Pyflakes", preview: false };
test("inherited Ruff selectors use specificity and ignore wins ties", () => {
    const parent = preset(["ALL"], ["F"]);
    expect(selection("ruff", preset([]), preset(["F"]))(rule)).toBe(true);
    expect(selection("ruff", preset([]), parent)(rule)).toBe(false);
    expect(selection("ruff", preset(["F401"]), parent)(rule)).toBe(true);
    expect(selection("ruff", preset(["F401"]), preset([], ["F401"]))(rule)).toBe(false);
    expect(selection("ruff", preset(["ALL"]), undefined)(rule)).toBe(true);
    expect(selection("ruff", preset(["ALL"]))({ ...rule, preview: true })).toBe(false);
    expect(parent.ignore).toEqual(["F"]);
});
test("inherited Clippy groups and ty exclusions remain visible", () => {
    expect(
        selection("clippy", preset([]), preset(["pedantic"]))({ ...rule, group: "pedantic" }),
    ).toBe(true);
    expect(selection("ty", preset(["all"]), preset([], ["F401"]))(rule)).toBe(false);
});

test("ty preview rules do not require the Ruff preview switch", () => {
    const current = { ...preset(["F401"]), preview: false };
    expect(selection("ty", current)({ ...rule, preview: true })).toBe(true);
    expect(selection("ruff", current)({ ...rule, preview: true })).toBe(false);
});
