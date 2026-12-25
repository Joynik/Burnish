import { expect, test } from "bun:test";

import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { type Settings, translator } from "./model";
import { Results } from "./results";

const run = { id: 1, project: "/demo", reports: [] };
const refresh = () => {};
test("comparison modes require a baseline in both languages", () => {
    for (const language of ["en", "ru"]) {
        const t = translator({ language } as Settings);
        const html = renderToStaticMarkup(<Results run={run} t={t} refresh={refresh} />);
        expect(html).not.toContain(">" + t("New", "Новые") + "<");
    }
});

import { defaults, ReviewOptions, ReviewSummary, selectionFor } from "./review-options";
import { RunTimings } from "./run-timings";
const settings = {
    ...defaults,
    scope: 3,
    rev: " feature ",
    gate: 2,
    required: "ruff, ty",
    lines: true,
};
const q = {
    files: 2,
    new_errors: 1,
    new_warnings: 0,
    new_other: 0,
    existing: 0,
    ambiguous: 0,
    excluded: 0,
    resolved: 2,
    missing: [],
    code: 1,
    reason: "threshold",
};
const data = {
    total_ms: 14,
    setup_ms: 2,
    git_ms: 1,
    history_ms: 2,
    queue_ms: 0,
    cleanup_ms: 2,
    reference_ms: 7,
    doctor_ms: null,
    steps: [],
    process_peak_bytes: 2097152,
};
test("Git and gate options apply only to the selected scope", () => {
    const { git, policy } = selectionFor(settings);
    expect(git.since).toBe("feature");
    expect(git.review).toBe(true);
    expect(policy.require_tool).toEqual(["ruff", "ty"]);
    expect(selectionFor({ ...settings, scope: 0, gate: 0 })).toEqual({
        git: { changed: false, staged: false, review: false, lines: false, since: null },
        policy: {},
        incremental: false,
    });
    for (const language of ["en", "ru"]) {
        const t = translator({ language } as Settings);
        const panel = renderToStaticMarkup(
            <ReviewOptions o={settings} set={refresh} project="/demo" t={t} />,
        );
        expect(panel).toContain(t("Preview files", "Показать файлы"));
        const summary = renderToStaticMarkup(<ReviewSummary q={q} t={t} compared={42} />);
        expect(summary).toContain(t("New errors", "Новые ошибки"));
        expect(summary).toContain("#42");
        const timing = renderToStaticMarkup(<RunTimings t={t} previous={20} data={data} />);
        expect(timing).toContain("−6");
        expect(timing).toContain("2.0 MiB");
    }
});
