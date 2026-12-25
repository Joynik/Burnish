import {
    Check,
    Folder,
    FolderOpen,
    GitBranch,
    HardDrive,
    History,
    Layers,
    ListOrdered,
    type LucideIcon,
    Palette,
    SlidersHorizontal,
    SquarePen,
    Terminal,
    Wrench,
} from "lucide-react";
import * as React from "react";
import { type ReactNode, useEffect, useState } from "react";

import { Agents } from "./agents";
import { Catalog } from "./catalog";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { Factory, Retention, StepEditor } from "./controls";
import { Editor, Profiles } from "./editor";
import { useEvent } from "./event";
import { ConfirmAction, Help, Pick, Row, Seg, Selection } from "./fields";
import { label } from "./labels";
import { FolderSetting, ToolLocations, useLocations } from "./locations";
import { api, pick, type Run, type Save, type Settings, type Translate } from "./model";
import { PresetPreview } from "./preset-preview";
import { Repository } from "./repository";
import { Variables } from "./variables";
type Props = { s: Settings; save: Save; t: Translate };
const toolIcons = [Wrench, SlidersHorizontal, Layers, ListOrdered, SquarePen];
const preferencesIcons = [Palette, History, HardDrive, Folder, Terminal, GitBranch];
function Panel({
    icons,
    items,
    children,
}: {
    icons: LucideIcon[];
    items: string[];
    children: (n: number) => ReactNode;
}) {
    const [page, set] = useState(0);
    function openSection(j: number) {
        return () => {
            return set(j);
        };
    }
    return (
        <div className="panel">
            <aside>
                {items.map((item, j) => {
                    const Icon = icons[j];
                    return (
                        <Button
                            key={item}
                            variant="ghost"
                            aria-pressed={page === j}
                            onClick={openSection(j)}
                        >
                            <Icon />
                            {item}
                        </Button>
                    );
                })}
            </aside>
            <div>
                <h1>{items[page]}</h1>
                {children(page)}
            </div>
        </div>
    );
}
export function Tools({ s, t, save }: Props) {
    const [name, select] = useState("ruff-standard");
    const [drafts, draft] = useState<Settings["presets"]>({});
    const [revision, reset] = useState(0);
    const p = drafts[name] ?? s.presets[name];
    const projects = React.useMemo(() => Object.keys(s.projects), [s.projects]);
    const editing = React.useMemo(
        () => ({ ...s, presets: { ...s.presets, [name]: p } }),
        [s, name, p],
    );
    const change = useEvent((patch: Partial<typeof p>) => {
        const next = { ...p, ...patch };
        if (JSON.stringify(next) !== JSON.stringify(p)) {
            draft({ ...drafts, [name]: next });
        }
    });
    const stage: Save = useEvent((patch: Partial<Settings>) => {
        const copy = Object.keys(patch.presets ?? {}).find((k) => !s.presets[k]);
        if (copy && patch.presets) {
            save({ presets: { ...s.presets, [copy]: patch.presets[copy] } });
        } else if (patch.presets) {
            change(patch.presets[name]);
        }
    });
    const discard = useEvent(() => {
        const rest = { ...drafts };
        delete rest[name];
        draft(rest);
        reset(revision + 1);
    });
    const apply = useEvent(() => {
        save({ presets: editing.presets });
        discard();
    });
    const toolPages = React.useMemo(
        () => [
            t("Tools", "Инструменты"),
            t("Presets", "Пресеты"),
            t("Profiles", "Профили"),
            t("Levels", "Уровни"),
            t("Tool editor", "Конструктор"),
        ],
        [t],
    );
    const toggleProject = useEvent((project_mode: boolean) => {
        return change({ project_mode });
    });
    const enablePreview = useEvent((preview: boolean) => {
        return change({ preview });
    });
    const tool = name.split("-")[0];
    function assignProfile(k: string) {
        return (x: string) => {
            return save({ levels: { ...s.levels, [k]: x } });
        };
    }
    function changeRules(k: "rules" | "ignore") {
        return (e: React.FocusEvent<HTMLInputElement>) => {
            return change({
                [k]: e.target.value
                    .split(",")
                    .map((x) => x.trim())
                    .filter(Boolean),
            });
        };
    }
    return (
        <Panel icons={toolIcons} items={toolPages}>
            {(j) => {
                return j === 0 ? (
                    <ToolLocations {...{ s, t, save }} />
                ) : j === 1 ? (
                    <>
                        <Selection
                            title={t("Editing preset", "Редактируемый пресет")}
                            hint={t(
                                "Changes apply to every profile using this preset.",
                                "Изменения затронут все профили с этим пресетом.",
                            )}
                        >
                            <Pick
                                label={t("Preset", "Пресет")}
                                items={Object.keys(s.presets)}
                                value={name}
                                set={select}
                            />
                        </Selection>
                        {drafts[name] && (
                            <PresetPreview
                                key={name}
                                projects={projects}
                                name={name}
                                candidate={p}
                                t={t}
                                apply={apply}
                                discard={discard}
                            />
                        )}
                        <StepEditor
                            key={name + revision}
                            s={editing}
                            t={t}
                            save={stage}
                            name={name}
                            select={select}
                        />
                        <Row
                            title={
                                <>
                                    {t("Use project settings", "Использовать настройки проекта")}{" "}
                                    <Help
                                        text={t(
                                            "Use the tool’s project configuration instead of the rules in this preset.",
                                            "Использовать конфигурацию инструмента из проекта вместо правил этого пресета.",
                                        )}
                                    />
                                </>
                            }
                        >
                            <Switch
                                aria-label={t(
                                    "Use project settings",
                                    "Использовать настройки проекта",
                                )}
                                disabled={tool === "bunlint" || tool === "bunfmt"}
                                checked={p.project_mode}
                                onCheckedChange={toggleProject}
                            />
                        </Row>
                        {tool === "ruff" && (
                            <Row
                                title={
                                    <>
                                        {t("Preview rules", "Экспериментальные правила")}{" "}
                                        <Help
                                            text={t(
                                                "Allow selected experimental Ruff rules. Their behavior can change between versions.",
                                                "Разрешить выбранные экспериментальные правила Ruff. Их поведение может измениться в другой версии.",
                                            )}
                                        />
                                    </>
                                }
                            >
                                <Switch
                                    aria-label={t("Preview rules", "Экспериментальные правила")}
                                    checked={p.preview}
                                    onCheckedChange={enablePreview}
                                    disabled={p.project_mode}
                                />
                            </Row>
                        )}
                        {(["rules", "ignore"] as const).map((k, i) => {
                            return (
                                <Row
                                    key={k}
                                    title={i ? t("Ignore", "Исключить") : t("Rules", "Правила")}
                                >
                                    <Input
                                        aria-label={
                                            i ? t("Ignore", "Исключить") : t("Rules", "Правила")
                                        }
                                        key={name + k + p[k].join(",")}
                                        defaultValue={p[k].join(", ")}
                                        onBlur={changeRules(k)}
                                    />
                                </Row>
                            );
                        })}
                        {["ruff", "ty", "clippy"].includes(tool) && (
                            <Catalog
                                parent={s.presets[p.parent]}
                                key={name}
                                {...{ tool, p, t, change }}
                            />
                        )}
                    </>
                ) : j === 2 ? (
                    <>
                        <Factory {...{ s, t, save }} />
                        <Profiles {...{ s, t, save }} />
                    </>
                ) : j === 4 ? (
                    <Editor {...{ s, t, save }} />
                ) : (
                    Object.entries(s.levels).map(([k, v]) => {
                        return (
                            <Row key={k} title={k}>
                                <Pick
                                    label={k}
                                    items={Object.keys(s.profiles)}
                                    value={v}
                                    set={assignProfile(k)}
                                />
                            </Row>
                        );
                    })
                );
            }}
        </Panel>
    );
}
function Data({
    history,
    open,
    t,
    invalidate,
}: {
    invalidate: (path: string) => void;
    history: boolean;
    open: (r: Run) => void;
    t: Translate;
}) {
    const [rows, set] = useState<[number | string, string, number, boolean][]>([]),
        [error, fail] = useState("");
    useEffect(() => {
        api<typeof rows>(history ? "history" : "storage")
            .then(set)
            .catch((e) => fail(String(e)));
    }, [history]);
    function clear(path: string) {
        return async () => {
            try {
                await api("clear_history", path);
                invalidate(path);
                set(rows.filter((row) => row[1] !== path));
            } catch (e) {
                fail(String(e));
            }
        };
    }
    function loadRun(id: string | number) {
        return () => {
            return api<Run>("results", id)
                .then(open)
                .catch((e) => fail(String(e)));
        };
    }
    const total = history ? 0 : rows.reduce((sum, row) => sum + row[2], 0);
    const size = (bytes: number) =>
        (bytes / 1048576).toLocaleString(document.documentElement.lang, {
            maximumFractionDigits: 2,
        }) + t(" MB", " МБ");
    return (
        <>
            {error && <pre role="alert">{error}</pre>}
            {!error && !rows.length && (
                <small className="empty">{t("No records", "Нет записей")}</small>
            )}
            {!history && rows.length > 0 && (
                <div className="capacity">
                    <small>{t("Total disk usage", "Занято на диске")}</small>
                    <b>{size(total)}</b>
                </div>
            )}
            {rows.map(([id, path, n, pin]) => {
                return (
                    <Row
                        key={id}
                        title={history ? (pin ? "★ #" : "#") + id : label(String(id), t)}
                        hint={path}
                    >
                        {history ? (
                            <span>
                                <Button variant="outline" onClick={loadRun(id)}>
                                    {new Date(n * 1000).toLocaleString(
                                        document.documentElement.lang,
                                    )}
                                </Button>
                                <ConfirmAction
                                    t={t}
                                    action={clear(path)}
                                    label={t("Clear project history", "Очистить историю проекта")}
                                    message={
                                        t(
                                            "Delete all runs and pins for ",
                                            "Удалить проверки и закреплённые результаты для ",
                                        ) +
                                        path +
                                        "?"
                                    }
                                />
                            </span>
                        ) : (
                            <div className="usage">
                                <meter
                                    aria-label={label(String(id), t)}
                                    min={0}
                                    max={total || 1}
                                    value={n}
                                />
                                <b>{size(n)}</b>
                            </div>
                        )}
                    </Row>
                );
            })}
        </>
    );
}
export function Preferences({
    s,
    t,
    save,
    open,
    colors,
    invalidate,
}: Props & { invalidate: (path: string) => void; open: (r: Run) => void; colors: string[][] }) {
    const accents = [
        t("Blue", "Синий"),
        t("Red", "Красный"),
        t("Green", "Зелёный"),
        t("Orange", "Оранжевый"),
    ];
    const [revision, refresh] = React.useReducer((n: number) => n + 1, 0);
    const themeNames = React.useMemo(() => [t("Light", "Светлая"), t("Dark", "Тёмная")], [t]);
    const localeNames = React.useMemo(() => ["English", "Русский"], []);
    const settingsPages = React.useMemo(
        () => [
            t("Appearance", "Оформление"),
            t("History", "История"),
            t("Storage", "Хранилище"),
            t("Paths", "Пути"),
            t("CLI and Skill", "CLI и Skill"),
            t("Repository", "Репозиторий"),
        ],
        [t],
    );
    const variablesChanged = useEvent((variables: Settings["variables"]) => save({ variables }));
    const switchLanguage = useEvent((v: string) => {
        return save({ language: v === "English" ? "en" : "ru" });
    });
    const switchTheme = useEvent((i: number) => {
        return save({ dark: !!i });
    });
    const { locations, error: locationError } = useLocations(s.paths);
    function changeAccent(color: number) {
        return () => {
            return save({ color });
        };
    }
    return (
        <Panel icons={preferencesIcons} items={settingsPages}>
            {(j) => {
                return j === 0 ? (
                    <>
                        <Row title={t("Interface language", "Язык интерфейса")}>
                            <Pick
                                label={t("Language", "Язык")}
                                value={s.language === "en" ? "English" : "Русский"}
                                items={localeNames}
                                set={switchLanguage}
                            />
                        </Row>
                        <Row title={t("Theme", "Тема")}>
                            <Seg value={Number(s.dark)} items={themeNames} set={switchTheme} />
                        </Row>
                        <Row title={t("Accent", "Акцент")}>
                            <span>
                                {colors.map((pair, color) => {
                                    const swatch = colorStyle(pair[Number(s.dark)]);

                                    return (
                                        <button
                                            key={pair[0]}
                                            className="dot"
                                            aria-label={accents[color]}
                                            title={accents[color]}
                                            aria-pressed={s.color === color}
                                            style={swatch}
                                            onClick={changeAccent(color)}
                                        >
                                            {s.color === color ? <Check /> : null}
                                        </button>
                                    );
                                })}
                            </span>
                        </Row>
                    </>
                ) : j === 5 ? (
                    <Repository {...{ s, t, save }} />
                ) : j === 4 ? (
                    <Agents s={s} t={t} />
                ) : j === 3 ? (
                    <>
                        <Variables t={t} values={s.variables} change={variablesChanged} />
                        {locationError && <pre role="alert">{locationError}</pre>}
                        <FolderSetting {...{ s, t, save }} root={locations?.root} kind="cache" />
                        <DatabasePath {...{ s, t, save }} root={locations?.root} />
                        <FolderSetting
                            {...{ s, t, save }}
                            root={locations?.root}
                            kind="temporary"
                        />
                    </>
                ) : (
                    <>
                        <Data
                            invalidate={invalidate}
                            key={j + "-" + revision}
                            history={j === 1}
                            open={open}
                            t={t}
                        />
                        {j === 2 && <Retention refresh={refresh} {...{ s, t, save }} />}
                    </>
                );
            }}
        </Panel>
    );
}

function colorStyle(background: string) {
    return { background };
}

function DatabasePath({ s, save, t, root }: Props & { root?: string }) {
    const [target, choose] = useState(""),
        [error, fail] = useState("");
    const select = useEvent(async () => {
        try {
            choose((await pick()) ?? "");
            fail("");
        } catch (e) {
            fail(String(e));
        }
    });
    const migrate = useEvent(async () => {
        try {
            const next = await api<Settings>("relocate", target);
            save(next);
            choose("");
            fail("");
        } catch (e) {
            fail(String(e));
        }
    });
    return (
        <>
            <section className="folder-setting">
                <b>{t("History database folder", "Папка базы данных проверок")}</b>
                <small>
                    {t(
                        "Contains saved runs and comparisons. Changing folders copies the database.",
                        "Здесь хранятся результаты и сравнения. При смене папки Burnish скопирует базу.",
                    )}
                </small>
                <div className="folder-path">
                    <code>{s.database || (root ? root + "/database" : "…")}</code>
                    <Button variant="outline" onClick={select}>
                        <FolderOpen />
                        {t("Choose folder", "Выбрать папку")}
                    </Button>
                </div>
            </section>
            {target && (
                <Row
                    title={target}
                    hint={t(
                        "The original remains as a backup. Choose a folder without runs.sqlite.",
                        "Старая база останется резервной копией. Выберите папку без runs.sqlite.",
                    )}
                >
                    <ConfirmAction
                        label={t("Copy and verify", "Скопировать и проверить")}
                        message={t("Switch to the verified copy?", "Перейти на проверенную копию?")}
                        t={t}
                        action={migrate}
                    />
                </Row>
            )}
            {error && <pre>{error}</pre>}
        </>
    );
}
