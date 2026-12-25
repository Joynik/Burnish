import { invoke } from "@tauri-apps/api/core";
export const api = <T>(op: string, data: unknown = null) => invoke<T>("api", { op, data });
export const pick = () => invoke<string | null>("pick");
export type Strings = Record<string, string>;
export interface Project {
    runners?: Strings;
    languages: string[];
    paths: Strings;
    levels: Strings;
    profiles: Record<string, string[]>;
    variables: Strings;
}
export interface Preset {
    parent: string;
    rules: string[];
    ignore: string[];
    preview: boolean;
    project_mode: boolean;
    timeout: number;
    directory: string;
    disabled: boolean;
    errors_only?: boolean;
    stop_on_error: boolean;
    stop_on_findings: boolean;
}
export interface Settings {
    variables: Strings;
    repository: string;
    language: string;
    dark: boolean;
    color: number;
    projects: Record<string, Project>;
    paths: Strings;
    levels: Strings;
    presets: Record<string, Preset>;
    profiles: Record<string, string[]>;
    cache: string;
    temporary: string;
    database: string;
    history_days: number;
    history_mb: number;
    cache_mb: number;
    tools: Record<string, unknown>;
}
export interface Finding {
    change?: string;
    excluded?: boolean;
    file: string;
    line: number;
    column: number;
    code: string;
    message: string;
    severity: string;
    tool: string;
}
export interface Report {
    tool: string;
    findings: Finding[];
    original: string;
    stderr: string;
    status: string;
}
export interface Timings {
    total_ms: number;
    setup_ms: number;
    queue_ms: number;
    doctor_ms: number | null;
    steps: { tool: string; elapsed_ms: number; cache_directory: string; cache_nonempty: boolean }[];
}
export interface Run {
    timings?: Timings | null;
    pin_blocker?: "incomplete" | "external" | null;
    resolved?: Finding[];
    compared_to?: number;
    warning?: string;
    id: number;
    project: string;
    reports: Report[];
}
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
export function unstructured(report: Report) {
    return report.status === "findings" && !report.findings.length;
}
