import type { Preset } from "./model";
type Rule = { code: string; group: string; preview: boolean };

// Rust merges the direct parent and child lists. Ruff gives the more specific
// selector priority, and ignore wins a tie.
export function selection(tool: string, preset: Preset, parent?: Preset) {
    const rules = [...preset.rules, ...(parent?.rules ?? [])];
    const ignored = [...preset.ignore, ...(parent?.ignore ?? [])];
    function score(selectors: string[], rule: Rule) {
        let best = -1;
        for (const id of selectors) {
            if (id === rule.code) {
                return Number.MAX_SAFE_INTEGER;
            }
            if (id.toLowerCase() === "all") {
                best = Math.max(best, 0);
            } else if (id && tool === "ruff" && rule.code.startsWith(id)) {
                best = Math.max(best, id.length);
            } else if (tool === "clippy" && rule.group === id) {
                best = Math.max(best, 1);
            }
        }
        return best;
    }
    return (rule: Rule) => {
        if (tool === "ruff" && rule.preview && (!preset.preview || !rules.includes(rule.code))) {
            return false;
        }
        return score(rules, rule) > score(ignored, rule);
    };
}
