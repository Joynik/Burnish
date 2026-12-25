import { invoke } from "@tauri-apps/api/core";
export const api = <T>(op: string, data: unknown = null) => invoke<T>("api", { op, data });
export const pick = () => invoke<string | null>("pick");
export type Strings = Record<string, string>;
import type { Policy, Report, Run as StoredRun, Settings, Summary } from "./contracts";
export type { Project, Preset, Settings, Finding, Timings } from "./contracts";
export type Run = Omit<StoredRun, "reports"> & {
    pin_blocker?: "incomplete" | "external" | null;
    quality?: Summary;
    policy?: Policy;
    previous_ms?: number | null;
    reports: (Report & { count?: number })[];
};
export const translator = (s: Settings) => (en: string, ru: string) =>
    s.language === "ru" ? ru : en;
export type Translate = ReturnType<typeof translator>;
export type Save = (patch: Partial<Settings>) => void;
export const levels = ["light", "standard", "strict"];
export function filterRows(run: Run, tool: string, severity: string, term: string) {
    return run.reports
        .flatMap((r) => r.findings)
        .filter(
            (r) =>
                (!tool || tool === r.tool) &&
                (!severity || r.severity === severity) &&
                [r.code, r.message, r.file].join(" ").toLowerCase().includes(term.toLowerCase()),
        );
}

export function duplicateFactory(
    s: Settings,
    factory: Settings,
    profile: string,
): Partial<Settings> {
    const base = factory.profiles[profile];
    if (!base?.length) {
        throw Error("Unknown profile");
    }
    let revision = 1;
    while (
        s.profiles[profile + "-copy" + revision] ||
        base.some((k) => s.presets[k + "-copy" + revision])
    ) {
        revision += 1;
    }
    const suffix = "-copy" + revision;
    const presets = { ...s.presets };
    for (const k of base) {
        presets[k + suffix] = structuredClone(factory.presets[k]);
    }
    return {
        presets,
        profiles: { ...s.profiles, [profile + suffix]: base.map((k) => k + suffix) },
    };
}

export function memberships(s: Settings, id: string) {
    return Object.keys(s.profiles).filter((profile) =>
        s.profiles[profile].some((step) => step.split("-")[0] === id),
    );
}
export function unstructured(report: Report & { count?: number }) {
    return report.status === "findings" && !(report.count ?? report.findings.length);
}
