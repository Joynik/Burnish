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
