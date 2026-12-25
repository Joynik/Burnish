import { ChevronDown, ChevronRight, CircleAlert, TriangleAlert } from "lucide-react";
import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Seg } from "./fields";
import { filterRows, type Finding, type Run, type Translate } from "./model";
export function Results({ run, t }: { run: Run; t: Translate }) {
    const [tab, view] = useState(0),
        [split, layout] = useState(0),
        [tool, select] = useState(""),
        [severity, filter] = useState(""),
        [q, search] = useState(""),
        [index, open] = useState(0);
    const rows = filterRows(run, tool, severity, q);
    const views = React.useMemo(
        () => [
            t("Human", "Для человека"),
            t("Original", "Оригинал"),
            t("Agent", "Для агента"),
            "JSON",
        ],
        [t],
    );
    const layouts = React.useMemo(() => [t("Inline", "В списке"), t("Side by side", "Сбоку")], [t]);
    const searchText = React.useCallback((e: React.ChangeEvent<HTMLInputElement>) => {
        search(e.target.value);
        open(0);
    }, []);
    function chooseTool(r: Run["reports"][number]) {
        return () => {
            select(tool === r.tool ? "" : r.tool);
            open(0);
        };
    }
    function chooseSeverity(s: string) {
        return () => {
            filter(severity === s ? "" : s);
            open(0);
        };
    }
    function expand(i: number) {
        return () => {
            return open(!split && index === i ? -1 : i);
        };
    }
    return (
        <>
            <div className="strip">
                {run.reports.map((r) => {
                    return (
                        <Button
                            key={r.tool}
                            variant="ghost"
                            aria-pressed={tool === r.tool}
                            onClick={chooseTool(r)}
                        >
                            {r.tool} · {r.findings.length}
                        </Button>
                    );
                })}
                <small>
                    #{run.id} · {run.project}
                </small>
            </div>
            {run.reports
                .filter((r) => r.stderr || !["passed", "findings"].includes(r.status))
                .map((r) => (
                    <pre key={r.tool}>
                        {r.tool} · {r.status} {r.stderr}
                    </pre>
                ))}
            <div className="flexline">
                <Seg items={views} value={tab} set={view} />
                {!tab && <Seg items={layouts} value={split} set={layout} />}
            </div>
            {tab !== 1 && (
                <div className="line">
                    {["error", "warning", "info"].map((s, i) => {
                        return (
                            <Button
                                key={s}
                                variant="ghost"
                                aria-pressed={severity === s}
                                onClick={chooseSeverity(s)}
                            >
                                {
                                    [
                                        t("Errors", "Ошибки"),
                                        t("Warnings", "Предупреждения"),
                                        t("Info", "Информация"),
                                    ][i]
                                }{" "}
                                · {filterRows(run, tool, s, q).length}
                            </Button>
                        );
                    })}
                    <Input
                        value={q}
                        onChange={searchText}
                        placeholder={t("Search results", "Поиск по результатам")}
                    />
                </div>
            )}
            {tab === 1 ? (
                <pre>
                    {run.reports
                        .filter((r) => !tool || tool === r.tool)
                        .map((r) => r.original)
                        .join("\n")}
                </pre>
            ) : tab === 2 ? (
                <pre>
                    {rows
                        .map(
                            (r) =>
                                r.file +
                                ":" +
                                r.line +
                                ":" +
                                r.column +
                                " " +
                                r.severity +
                                " " +
                                r.tool +
                                " " +
                                r.code +
                                " " +
                                r.message,
                        )
                        .join("\n")}
                </pre>
            ) : tab === 3 ? (
                <pre>{JSON.stringify(rows, null, 2)}</pre>
            ) : !rows.length ? (
                <p>{t("No matching diagnostics", "Нет подходящих сообщений")}</p>
            ) : (
                <div className={split ? "split" : ""}>
                    <div>
                        {rows.map((r, i) => {
                            return (
                                <div key={JSON.stringify(r)}>
                                    <button
                                        className="finding"
                                        aria-expanded={i === index}
                                        onClick={expand(i)}
                                    >
                                        {r.severity === "error" ? (
                                            <CircleAlert className="red" />
                                        ) : (
                                            <TriangleAlert className="gold" />
                                        )}
                                        <div>
                                            <b>{r.message}</b>
                                            <small>
                                                {r.tool} · {r.code}
                                            </small>
                                        </div>
                                        <code>
                                            {r.file}:{r.line}:{r.column}
                                        </code>
                                        {i === index ? <ChevronDown /> : <ChevronRight />}
                                    </button>
                                    {!split && index === i && detail(r)}
                                </div>
                            );
                        })}
                    </div>
                    {!!split && detail(rows[index] ?? rows[0])}
                </div>
            )}
        </>
    );
}
const detail = (r: Finding) => (
    <article>
        <small>
            {r.file}:{r.line}:{r.column}
        </small>
        <h3>
            {r.tool} · {r.code}
        </h3>
        <pre>{r.message}</pre>
    </article>
);
