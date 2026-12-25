import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { Profiles } from "./editor";
import { useEvent } from "./event";
import { ConfirmAction, Pick, Row } from "./fields";
import { label, warning } from "./labels";
import {
    api,
    duplicateFactory,
    type Preset,
    type Project,
    type Save,
    type Settings,
    type Translate,
} from "./model";
import { Variables } from "./variables";
type Props = { s: Settings; save: Save; t: Translate };
export function Retention({ s, t, save, refresh }: Props & { refresh: () => void }) {
    const [message, show] = useState("");
    function change(k: "history_days" | "history_mb" | "cache_mb") {
        return (e: React.FocusEvent<HTMLInputElement>) => {
            if (e.target.validity.valid) {
                save({ [k]: Number(e.target.value) });
            }
        };
    }
    const clean = useEvent(async () => {
        try {
            const n = await api<number>("clear_cache");
            refresh();
            show(
                t("Removed ", "Удалено ") +
                    (n / 1048576).toLocaleString(document.documentElement.lang, {
                        maximumFractionDigits: 2,
                    }) +
                    t(" MB", " МБ"),
            );
        } catch (e) {
            show(String(e));
        }
    });
    return (
        <>
            {(["history_days", "history_mb", "cache_mb"] as const).map((k, i) => (
                <Row
                    title={
                        [
                            t("History · days", "История · дни"),
                            t("History · MB", "История · МБ"),
                            t("Cache · MB", "Кеш · МБ"),
                        ][i]
                    }
                    key={k}
                >
                    <Input
                        aria-label={
                            [
                                t("History retention in days", "Срок хранения истории в днях"),
                                t("History limit in MB", "Размер истории в МБ"),
                                t("Cache limit in MB", "Размер кеша в МБ"),
                            ][i]
                        }
                        required
                        type="number"
                        min="1"
                        max="1000000"
                        defaultValue={s[k]}
                        onBlur={change(k)}
                    />
                </Row>
            ))}
            <div className="line">
                <ConfirmAction
                    t={t}
                    label={t("Clear cache", "Очистить кеш")}
                    message={t("Clear unused caches?", "Очистить неиспользуемые кеши?")}
                    action={clean}
                />
                {message}
            </div>
        </>
    );
}
export function ProjectSettings({
    s,
    t,
    save,
    path,
    invalidate,
}: { path: string; invalidate: (path: string) => void } & Props) {
    const p = s.projects[path];
    function patch(v: Partial<Project>) {
        save({ projects: { ...s.projects, [path]: { ...p, ...v } } });
    }
    const edit = useEvent((e: React.FocusEvent<HTMLInputElement>) =>
        patch({
            languages: [
                ...new Set(
                    e.target.value
                        .toLowerCase()
                        .split(",")
                        .map((x) => x.trim())
                        .filter(Boolean),
                ),
            ],
        }),
    );
    const variablesChanged = useEvent((variables: Project["variables"]) => patch({ variables }));
    function mapping(key: string) {
        return (value: string) => {
            const levels = { ...p.levels };
            if (value === "—") {
                delete levels[key];
            } else {
                levels[key] = value;
            }
            patch({ levels });
        };
    }
    const runners = React.useMemo(() => [t("Direct", "Напрямую"), "uv", "mise"], [t]);
    function runner(key: string) {
        return (v: string) =>
            patch({ runners: { ...p.runners, [key]: v === runners[0] ? "" : v } });
    }
    function changePath(key: string) {
        return (e: React.FocusEvent<HTMLInputElement>) =>
            patch({ paths: { ...p.paths, [key]: e.target.value } });
    }
    const list = React.useMemo(
        () => ["—", ...Object.keys({ ...s.profiles, ...p.profiles })],
        [s.profiles, p.profiles],
    );
    return (
        <details>
            <summary>{t("Project overrides", "Настройки проекта")}</summary>
            <Variables values={p.variables} t={t} change={variablesChanged} />
            <ProjectData t={t} invalidate={invalidate} path={path} />
            <Row title={t("Languages", "Языки")} hint="python, rust, javascript">
                <Input defaultValue={p.languages.join(", ")} onBlur={edit} />
            </Row>
            <details>
                <summary>{t("Project profiles", "Профили проекта")}</summary>
                <Profiles s={s} t={t} save={save} project={path} />
            </details>
            {Object.entries(s.levels)
                .filter(([k]) => p.languages.some((l) => k.startsWith(l + "-")))
                .map(([k, v]) => (
                    <Row key={k} title={k} hint={t("Inherited", "Наследует") + " · " + v}>
                        <Pick label={k} items={list} value={p.levels[k] ?? "—"} set={mapping(k)} />
                    </Row>
                ))}
            {["ruff", "ty", "cargo", "clippy", "bunlint", "bunfmt", ...Object.keys(s.tools)].map(
                (k) => (
                    <Row key={k} title={k}>
                        <Pick
                            items={runners}
                            value={p.runners?.[k] || runners[0]}
                            label={t("Runner", "Способ запуска")}
                            set={runner(k)}
                        />
                        <Input
                            placeholder={t(
                                "Trusted executable path",
                                "Путь к доверенной программе",
                            )}
                            defaultValue={p.paths[k] ?? ""}
                            onBlur={changePath(k)}
                        />
                    </Row>
                ),
            )}
        </details>
    );
}
export function StepEditor({
    name,
    s,
    t,
    save,
    select,
}: { name: string; select: (v: string) => void } & Props) {
    const p = s.presets[name],
        [copy, rename] = useState("");
    const patch = (values: Partial<Preset>) =>
        save({ presets: { ...s.presets, [name]: { ...p, ...values } } });
    const dir = useEvent((e: React.FocusEvent<HTMLInputElement>) =>
        patch({ directory: e.target.value || "." }),
    );
    const timeout = useEvent((e: React.FocusEvent<HTMLInputElement>) => {
        if (e.target.validity.valid) {
            patch({ timeout: Number(e.target.value) });
        }
    });
    const change = useEvent((e: React.ChangeEvent<HTMLInputElement>) => rename(e.target.value));
    const key = name.split("-")[0] + "-" + copy;
    const valid = /^[a-zA-Z0-9_]+$/.test(copy) && !s.presets[key];
    function add(inherit: boolean) {
        return () => {
            const next = inherit
                ? { ...p, parent: name, rules: [], ignore: [] }
                : {
                      ...p,
                      parent: "",
                      rules: [...(s.presets[p.parent]?.rules ?? []), ...p.rules],
                      ignore: [...(s.presets[p.parent]?.ignore ?? []), ...p.ignore],
                  };
            save({ presets: { ...s.presets, [key]: next } });
            select(key);
        };
    }
    function toggle(k: "disabled" | "stop_on_error" | "stop_on_findings") {
        return (v: boolean) => patch({ [k]: v });
    }
    return (
        <details>
            <summary>{t("Step options and inheritance", "Параметры шага и наследование")}</summary>
            {p.parent && (
                <small>{t("Inherits rules from ", "Наследует правила от ") + p.parent}</small>
            )}
            <Row
                title={t("Working directory", "Рабочая папка")}
                hint={t("Relative to project root", "Относительно корня проекта")}
            >
                <Input defaultValue={p.directory} onBlur={dir} />
            </Row>
            <Row title={t("Timeout · seconds", "Таймаут · секунды")}>
                <Input required type="number" min="1" defaultValue={p.timeout} onBlur={timeout} />
            </Row>
            {(["disabled", "stop_on_error", "stop_on_findings"] as const).map((k, i) => (
                <Row
                    key={k}
                    title={
                        [
                            t("Disable step", "Отключить шаг"),
                            t("Stop on failure", "Остановить при сбое"),
                            t("Stop on findings", "Остановить при замечаниях"),
                        ][i]
                    }
                >
                    <Switch
                        aria-label={
                            [
                                t("Disable step", "Отключить шаг"),
                                t("Stop on failure", "Остановить при сбое"),
                                t("Stop on findings", "Остановить при замечаниях"),
                            ][i]
                        }
                        checked={p[k]}
                        onCheckedChange={toggle(k)}
                    />
                </Row>
            ))}
            <div className="line">
                <Input placeholder={t("New name", "Новое имя")} value={copy} onChange={change} />
                <Button disabled={!valid} onClick={add(false)}>
                    {t("Duplicate", "Копировать")}
                </Button>
                <Button disabled={!valid || !!p.parent} onClick={add(true)}>
                    {t("Inherit", "Наследовать")}
                </Button>
            </div>
        </details>
    );
}
export function Explanation({
    text,
    t,
    trust,
}: {
    text: string;
    t: Translate;
    trust: (tool: string, path: string) => void;
}) {
    const steps = JSON.parse(text) as {
        tool: string;
        executable: string;
        launcher?: string;
        version: string;
        catalog: string;
        notes: string[];
        coverage?: {
            requested: number;
            catalog_matches: number;
            verified_active: number | null;
            version_matches: boolean;
            missing: string[];
            preview_required: string[];
        };
        candidates: string[];
        directory: string;
        rule_sources: Record<string, string[]>;
        source: string;
        profile: string;
        profile_source: string;
        definition_source?: string;
        preset: string;
        settings: Preset;
    }[];
    function accept(tool: string, path: string) {
        return () => trust(tool, path);
    }
    return (
        <>
            {steps.map((x) => (
                <details key={x.tool} open>
                    <summary>
                        {x.tool} · {x.profile} → {x.preset}
                    </summary>
                    {x.version && (
                        <Row
                            title={x.version}
                            hint={x.catalog ? t("Catalog", "Каталог") + " " + x.catalog : undefined}
                        />
                    )}
                    {x.coverage && (
                        <Row
                            title={t("Rule coverage", "Охват правил")}
                            hint={t(
                                "Catalog matches are estimates. Only tools that report active rules can confirm the count.",
                                "Совпадения с каталогом дают оценку. Только сам инструмент может подтвердить число активных правил.",
                            )}
                        >
                            <div className="stack">
                                <small>
                                    {t("Requested selectors", "Запрошено селекторов")} ·{" "}
                                    {x.coverage.requested}
                                </small>
                                <small>
                                    {t("Catalog matches", "По каталогу")} ·{" "}
                                    {x.coverage.requested
                                        ? x.coverage.catalog_matches
                                        : t("Tool defaults", "Выбор инструмента")}
                                </small>
                                <small>
                                    {t("Confirmed active", "Подтверждено активных")} ·{" "}
                                    {x.coverage.verified_active ?? t("Unknown", "Неизвестно")}
                                </small>
                            </div>
                        </Row>
                    )}
                    {x.notes.map((note) => (
                        <small key={note}>{warning(note, t)}</small>
                    ))}
                    {x.launcher && <Row title={t("Runner", "Способ запуска")} hint={x.launcher} />}
                    <Row title={x.executable} hint={label(x.source, t)} />
                    <Row title={t("Working directory", "Рабочая папка")} hint={x.directory} />
                    {x.candidates
                        .filter((v) => v !== x.executable)
                        .map((v) => (
                            <Row key={v} title={v}>
                                <ConfirmAction
                                    t={t}
                                    action={accept(x.tool, v)}
                                    label={t("Use for project", "Для проекта")}
                                    message={t(
                                        "Trust this executable?",
                                        "Доверять этой программе?",
                                    )}
                                />
                            </Row>
                        ))}
                    <Row
                        title={x.profile}
                        hint={
                            t("Profile source", "Источник профиля") +
                            " · " +
                            label(x.definition_source || x.profile_source, t)
                        }
                    />
                    <Row
                        title={t("Profile selection", "Выбор профиля")}
                        hint={label(x.profile_source, t)}
                    />
                    <Row title={t("Rules", "Правила")}>{x.settings.rules.join(", ")}</Row>
                    <Row title={t("Ignored", "Исключены")}>{x.settings.ignore.join(", ")}</Row>
                    <details>
                        <summary>{t("Rule sources", "Источники правил")}</summary>
                        {Object.entries(x.rule_sources).map(([k, v]) => (
                            <Row key={k} title={k} hint={v.join(" → ")} />
                        ))}
                    </details>
                    {x.settings.parent && (
                        <Row title={t("Parent", "Родитель")}>{x.settings.parent}</Row>
                    )}
                </details>
            ))}
            <details>
                <summary>JSON</summary>
                <pre>{text}</pre>
            </details>
        </>
    );
}

export function Factory({ s, t, save }: Props) {
    const [factory, set] = useState<Settings>(),
        [error, fail] = useState("");
    const load = useEvent(async () => {
        try {
            set(await api<Settings>("factory"));
        } catch (e) {
            fail(String(e));
        }
    });
    function copy(name: string) {
        return () => save(duplicateFactory(s, factory!, name));
    }
    return (
        <details onToggle={load}>
            <summary>{t("Built-in profiles", "Встроенные профили")}</summary>
            {error}
            {factory &&
                Object.entries(factory.profiles).map(([name, steps]) => (
                    <Row key={name} title={name} hint={steps.join(" → ")}>
                        <Button variant="outline" onClick={copy(name)}>
                            {t("Create independent copy", "Создать независимую копию")}
                        </Button>
                    </Row>
                ))}
        </details>
    );
}

function ProjectData({
    t,
    path,
    invalidate,
}: {
    t: Translate;
    path: string;
    invalidate: (path: string) => void;
}) {
    const [usage, show] = useState<{
            runs: number;
            exclusions: number;
            caches: [string, number][];
        }>(),
        [error, fail] = useState("");
    function action(op: string) {
        return async () => {
            try {
                fail("");
                if (op !== "project_data") {
                    await api(op, path);
                    invalidate(path);
                }
                show(await api("project_data", path));
            } catch (e) {
                fail(String(e));
            }
        };
    }
    return (
        <details>
            <summary>{t("Project data", "Данные проекта")}</summary>
            <Button variant="outline" onClick={action("project_data")}>
                {t("Calculate usage", "Рассчитать объём")}
            </Button>
            {error && <pre>{error}</pre>}
            {usage && (
                <>
                    <Row title={t("Runs", "Проверки")}>{usage.runs}</Row>
                    <Row title={t("Exclusions", "Исключения")}>{usage.exclusions}</Row>
                    {usage.caches.map(([tool, n]) => (
                        <Row key={tool} title={tool}>
                            {(n / 1048576).toFixed(2)} MB
                        </Row>
                    ))}
                    <ConfirmAction
                        t={t}
                        action={action("revoke_agents")}
                        label={t("Revoke agent exclusions", "Отменить исключения агентов")}
                        message={t(
                            "Keep only user exclusions?",
                            "Оставить только ваши исключения?",
                        )}
                    />
                    <ConfirmAction
                        t={t}
                        action={action("reset_project")}
                        label={t("Reset project data", "Сбросить данные проекта")}
                        message={t(
                            "Delete runs, pins, exclusions and tool caches? Profiles and sources stay intact.",
                            "Удалить проверки, закрепления, исключения и кеши? Профили и исходники сохранятся.",
                        )}
                    />
                </>
            )}
        </details>
    );
}
