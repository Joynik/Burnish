import {
    ArrowDownWideNarrow,
    ChevronDown,
    ChevronRight,
    CircleAlert,
    Info,
    Pin,
    Search,
    TriangleAlert,
} from "lucide-react";
import * as React from "react";
import { useState } from "react";

import { AgentPreview } from "./agent-preview";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { ConfirmAction, Help, Pick, Seg } from "./fields";
import { Inspector } from "./inspector";
import { label, warning } from "./labels";
import { api, filterRows, type Finding, type Run, type Translate, unstructured } from "./model";
import { previewQueue } from "./preview-queue";
import { ReviewSummary } from "./review-options";
import { RunTimings } from "./run-timings";
type Item = Finding & { number: number };
type Page = {
    items: Item[];
    total: number;
    tools: Record<string, number>;
    levels: Record<string, number>;
};
const schedule = previewQueue();
export function Results({
    run,
    t,
    refresh,
}: {
    run: Run;
    t: Translate;
    refresh: (r: Run) => void;
}) {
    const [tab, view] = useState(0),
        [split, layout] = useState(0),
        [tool, select] = useState(""),
        [severity, filter] = useState(""),
        [input, search] = useState(""),
        [q, query] = useState(""),
        [index, open] = useState(0);
    const [humanMode, display] = useState(0),
        [sort, order] = useState(0),
        [page, move] = useState(0),
        [message, notify] = useState(""),
        [exclusions, review] = useState<
            {
                id: number;
                tool: string;
                rule: string;
                path: string;
                author: string;
                reason: string;
                hits: number;
                state: string;
                last_used: number | null;
                expires: number | null;
            }[]
        >([]);
    React.useEffect(() => {
        const handle = window.setTimeout(() => query(input), input ? 180 : 0);
        return () => window.clearTimeout(handle);
    }, [input]);
    const mode = tab === 0 ? humanMode : 0;
    const modes = React.useMemo(
        () => [
            t("Active", "Активные"),
            t("New", "Новые"),
            t("Existing", "Прежние"),
            t("Resolved", "Устранены"),
            t("Excluded", "Исключены"),
            ...(run.quality?.ambiguous ||
            filterRows(run, "", "", "").some((f) => f.change === "ambiguous")
                ? [t("Ambiguous", "Неоднозначные")]
                : []),
        ],
        [t, run],
    );
    const sorts = React.useMemo(
        () => [
            t("Default", "Порядок запуска"),
            t("File", "Файл"),
            t("Rule", "Правило"),
            t("Severity", "Важность"),
            t("Tool", "Инструмент"),
            t("Change", "Изменение"),
        ],
        [t],
    );
    const raw =
        mode === 0 ? run.reports.filter((r) => unstructured(r) && (!tool || tool === r.tool)) : [];
    const queryKey = JSON.stringify({
        format: "json",
        limit: 100,
        offset: page * 100,
        tool: tool || null,
        severity: severity || null,
        search: q,
        excluded_only: mode === 4,
        change: [null, "new", "existing", "resolved", null, "ambiguous"][mode],
        sort: [null, "file", "rule", "severity", "tool", "change"][sort],
    });
    const [result, receive] = useState<{ run: Run; key: string; data: Page }>();
    React.useEffect(() => {
        let active = true;
        schedule(
            () => api<Page>("page", { id: run.id, options: JSON.parse(queryKey) }),
            () => active,
        )
            .then((data) => {
                if (active && data) {
                    receive({ key: queryKey, run, data });
                    if (page > 0 && data.total <= page * 100) {
                        move(Math.max(0, Math.ceil(data.total / 100) - 1));
                    }
                }
                return data;
            })
            .catch((e) => {
                if (active) {
                    notify(String(e));
                }
            });
        return () => {
            active = false;
        };
    }, [run, queryKey, page]);
    const data = result?.key === queryKey && result.run === run ? result.data : null;
    const total = data?.total ?? 0;
    const last = Math.max(0, Math.ceil(total / 100) - 1);
    const current = page;
    const items = data?.items ?? [];
    function jump(n: number) {
        return () => {
            move(n);
            open(0);
        };
    }
    const sortBy = useEvent((n: number) => {
        order(n);
        move(0);
        open(0);
    });
    const selectSort = useEvent((v: string) => sortBy(sorts.indexOf(v)));
    const changeMode = useEvent(async (v: number) => {
        display(v);
        move(0);
        open(0);
        if (v === 4) {
            try {
                review(await api("exclusions", run.project));
            } catch (e) {
                notify(String(e));
            }
        }
    });
    const simple = React.useMemo(() => [modes[0], modes[4]], [modes]);
    const simpleMode = useEvent((n: number) => changeMode(n === 1 ? 4 : 0));
    const pinHelp =
        run.pin_blocker === "external"
            ? t(
                  "External project settings can change between runs. Use Burnish settings to pin a baseline.",
                  "Настройки проекта могут измениться. Для закрепления используйте настройки Burnish.",
              )
            : run.pin_blocker === "incomplete"
              ? t(
                    "Only completed checks can be pinned.",
                    "Можно закрепить только завершённую проверку.",
                )
              : t(
                    "Replace the baseline for this profile, tool configuration and selection of files. Other baselines stay pinned.",
                    "Заменить базу для этого профиля, настроек инструментов и выбранных файлов. Остальные базы сохранятся.",
                );
    const pin = useEvent(async () => {
        try {
            await api("pin", run.id);
            notify(t("Baseline saved", "Базовая проверка сохранена"));
        } catch (e) {
            notify(String(e));
        }
    });
    function action(op: string, payload: unknown) {
        return async () => {
            try {
                await api(op, payload);
                refresh(await api<Run>("results", { id: run.id, policy: run.policy }));
                await changeMode(mode);
            } catch (e) {
                notify(String(e));
            }
        };
    }
    function detail(r: Item) {
        const directory = r.file.split("/").slice(0, -1).join("/");
        return (
            <article>
                <small>
                    {r.file}:{r.line}:{r.column}
                </small>
                <h3>
                    {r.tool} · {r.code}
                </h3>
                <pre>{r.message}</pre>
                <Inspector id={run.id} r={r} t={t} key={r.number} />
                {!r.excluded && mode !== 3 && r.code && r.file && (
                    <Button variant="outline" onClick={action("exclude", { ...r, id: run.id })}>
                        {t("Exclude this rule in this file", "Исключить правило в файле")}
                    </Button>
                )}
                {!r.excluded && mode !== 3 && r.code && directory && (
                    <ConfirmAction
                        t={t}
                        label={t("Exclude in directory", "Исключить в папке")}
                        message={directory + " · " + r.code + "?"}
                        action={action("exclude", {
                            ...r,
                            file: directory,
                            directory: true,
                            id: run.id,
                        })}
                    />
                )}
            </article>
        );
    }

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
        move(0);
        open(0);
    }, []);
    function chooseTool(r: Run["reports"][number]) {
        return () => {
            select(tool === r.tool ? "" : r.tool);
            move(0);
            open(0);
        };
    }
    function chooseSeverity(s: string) {
        return () => {
            filter(severity === s ? "" : s);
            move(0);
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
                            {r.tool} ·{" "}
                            {unstructured(r) ? label(r.status, t) : (data?.tools[r.tool] ?? 0)}
                        </Button>
                    );
                })}
                <small>
                    #{run.id} · {run.project}
                </small>
            </div>
            {run.quality && <ReviewSummary q={run.quality} compared={run.compared_to} t={t} />}
            {run.timings && <RunTimings previous={run.previous_ms} data={run.timings} t={t} />}
            {run.reports
                .filter(
                    (r) =>
                        !unstructured(r) &&
                        (r.stderr || !["passed", "findings"].includes(r.status)),
                )
                .map((r) => (
                    <pre key={r.tool}>
                        {r.tool} · {label(r.status, t)} {r.stderr}
                    </pre>
                ))}
            {tab === 0 &&
                raw.map((r) => (
                    <pre key={r.tool}>
                        {r.tool} · {t("Unstructured findings", "Замечания в текстовом виде")}
                        {"\n"}
                        {[r.original, r.stderr].filter(Boolean).join("\n")}
                    </pre>
                ))}
            <div className="flexline views">
                <Seg items={views} value={tab} set={view} />
                {!tab && <Seg items={layouts} value={split} set={layout} />}
            </div>
            {run.warning && <small>{warning(run.warning, t)}</small>}
            {message && <output>{message}</output>}
            {!tab && (
                <>
                    <div className="flexline">
                        {run.compared_to ? (
                            <Seg items={modes} value={mode} set={changeMode} />
                        ) : (
                            <>
                                <Seg items={simple} value={mode === 4 ? 1 : 0} set={simpleMode} />
                                <small>
                                    {t("No comparable baseline", "Нет совместимой базы сравнения")}
                                </small>
                            </>
                        )}
                        <div className="baseline">
                            {run.compared_to && <small>Δ #{run.compared_to}</small>}
                            <Button
                                variant="outline"
                                onClick={pin}
                                disabled={Boolean(run.pin_blocker)}
                                title={pinHelp}
                            >
                                <Pin />
                                {t("Pin baseline", "Закрепить результат")}
                            </Button>
                            <Help text={pinHelp} />
                        </div>
                    </div>
                </>
            )}
            {mode === 4 &&
                exclusions.map((x) => (
                    <div className="exclusion-row" key={x.id}>
                        <div>
                            <strong>
                                {x.tool} · {x.rule}
                            </strong>{" "}
                            <code>{x.path}</code>
                            <small>
                                {label(x.author, t)} ·{" "}
                                {x.author === "User" && x.reason === "Desktop"
                                    ? label(x.reason, t)
                                    : x.reason}
                            </small>
                            <small>
                                {label(x.state, t)} · {t("Matches", "Срабатываний")} {x.hits}
                                {x.last_used &&
                                    " · " +
                                        t("Last used", "Последнее применение") +
                                        " " +
                                        new Date(x.last_used * 1000).toLocaleDateString(
                                            document.documentElement.lang,
                                        )}
                                {x.expires &&
                                    " · " +
                                        t("Expires", "Действует до") +
                                        " " +
                                        new Date(x.expires * 1000).toLocaleDateString(
                                            document.documentElement.lang,
                                        )}
                            </small>
                        </div>
                        {x.state !== "expired" && (
                            <Button
                                variant="outline"
                                onClick={action("set_exclusion_disabled", {
                                    id: x.id,
                                    project: run.project,
                                    disabled: x.state !== "disabled",
                                })}
                            >
                                {x.state === "disabled"
                                    ? t("Enable", "Включить")
                                    : t("Disable", "Отключить")}
                            </Button>
                        )}
                        <Button variant="outline" onClick={action("revoke", x.id)}>
                            {t("Undo", "Отменить")}
                        </Button>
                    </div>
                ))}
            {tab !== 1 && (
                <div className="line filters">
                    {["error", "warning", "info"].map((s, i) => {
                        return (
                            <Button
                                key={s}
                                data-severity={s}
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
                                · {data?.levels[s] ?? 0}
                            </Button>
                        );
                    })}
                    <div className="search">
                        <Search />
                        <Input
                            aria-label={t("Search results", "Поиск по результатам")}
                            value={input}
                            onChange={searchText}
                            placeholder={t("Search results", "Поиск по результатам")}
                        />
                    </div>
                    {!tab && (
                        <div className="sort">
                            <ArrowDownWideNarrow />
                            <Pick
                                label={t("Sort by", "Сортировка")}
                                items={sorts}
                                value={sorts[sort]}
                                set={selectSort}
                            />
                        </div>
                    )}
                </div>
            )}
            {!tab && last > 0 && (
                <div className="line">
                    <Button variant="outline" onClick={jump(current - 1)} disabled={current === 0}>
                        {t("Previous", "Назад")}
                    </Button>
                    <small>
                        {current * 100 + 1}–{current * 100 + items.length} / {total}
                    </small>
                    <Button
                        variant="outline"
                        onClick={jump(current + 1)}
                        disabled={current === last}
                    >
                        {t("Next", "Далее")}
                    </Button>
                </div>
            )}
            {tab === 1 ? (
                <Original key={JSON.stringify([run.id, tool])} id={run.id} tool={tool} t={t} />
            ) : tab === 2 || tab === 3 ? (
                <AgentPreview
                    key={JSON.stringify([run.id, tab, tool, severity, q])}
                    id={run.id}
                    policy={run.policy}
                    json={tab === 3}
                    search={q}
                    tool={tool}
                    severity={severity}
                    t={t}
                />
            ) : !data ? (
                <small>{t("Loading results", "Загрузка результатов")}</small>
            ) : !items.length ? (
                raw.length ? null : (
                    <p>{t("No matching diagnostics", "Нет подходящих сообщений")}</p>
                )
            ) : (
                <div className={split ? "diagnostics split" : "diagnostics"}>
                    <div>
                        {items.map((r, i) => {
                            return (
                                <div key={JSON.stringify(r)}>
                                    <button
                                        className="finding"
                                        aria-expanded={i === index}
                                        onClick={expand(i)}
                                    >
                                        {r.severity === "error" ? (
                                            <CircleAlert className="red" />
                                        ) : r.severity === "warning" ? (
                                            <TriangleAlert className="gold" />
                                        ) : (
                                            <Info />
                                        )}
                                        <div>
                                            <b>
                                                {r.change === "ambiguous" &&
                                                    t("Ambiguous · ", "Неоднозначно · ")}
                                                {r.message}
                                            </b>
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
                    {!!split && detail(items[index] ?? items[0])}
                </div>
            )}
        </>
    );
}

function Original({ id, tool, t }: { id: number; tool: string; t: Translate }) {
    const [output, set] = useState<string>();
    React.useEffect(() => {
        let active = true;
        const finish = (text: string) => {
            if (active) {
                set(text);
            }
        };
        api<string>("original", { id, tool })
            .then(finish)
            .catch((e: unknown) => finish(String(e)));
        return () => {
            active = false;
        };
    }, [id, tool]);
    return <pre>{output ?? t("Loading results…", "Загрузка результатов…")}</pre>;
}
