import { expect, test } from "bun:test";

import { topicNames, topics } from "./topics";

test("overlapping topics keep unused imports in both lists", () => {
    const matches = topics({ code: "F401", group: "Pyflakes", en: "unused import" });
    expect(matches).toContain(2);
    expect(matches).toContain(10);
});
test("all bundled rules have a valid topic, including the fallback", async () => {
    const names = topicNames((en) => en);
    const packs = await Promise.all(
        ["ruff", "ty", "clippy"].map((tool) =>
            Bun.file(import.meta.dir + "/../src-tauri/packs/" + tool + ".json").json(),
        ),
    );
    for (const { rules } of packs) {
        const ids = new Set<number>();
        for (const rule of rules) {
            const matches = topics(rule);
            if (!matches.length) {
                throw new Error(rule.code);
            }
            for (const id of matches) {
                ids.add(id);
            }
        }
        expect(Math.max(...ids)).toBeLessThan(names.length);
        expect(ids.size).toBeGreaterThan(3);
    }
    expect(topics({ code: "X", en: "Unknown", group: "Custom" })).toEqual([names.length - 1]);
});
