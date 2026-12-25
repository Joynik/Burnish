import { ArrowUp, Plus, X } from "lucide-react";
import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { Pick, Row } from "./fields";
import { api, memberships, type Preset, type Save, type Settings, type Translate } from "./model";
import { PackageEditor } from "./package-editor";
import { templates } from "./templates";
type Props = { s: Settings; t: Translate; save: Save };
const modes = ["native", "filter", "project"];
const formats = ["text", "json", "jsonl", "regex", "sarif"];
const base = {
    executable: "",
    args: ["{target}"],
    scope: "native",
    parser: { format: "json", fields: {}, records: "", pattern: "" },
    trusted: false,
    config: "",
    extension: "toml",
    stream: "stdout",
    findings: [1],
    variables: {},
};
const empty: Preset = {
    rules: [],
    ignore: [],
    directory: ".",
    parent: "",
    disabled: false,
    timeout: 120,
    project_mode: false,
    preview: false,
    stop_on_error: false,
    stop_on_findings: false,
};
const languages = ["python", "rust", "javascript", "shell", "markdown", "toml"];
export function Editor({ s, save, t }: Props) {
    const [project, choose] = useState(""),
        [target, scope] = useState(""),
        [running, run] = useState(false);
    const editTarget = useEvent((e: React.ChangeEvent<HTMLInputElement>) => scope(e.target.value));
    const [keysForArgs, setKeys] = useState<string[]>(["target"]);
    const scopeLabels = React.useMemo(
        () => ({
            native: t("Pass paths to tool", "Передавать пути инструменту"),
            filter: t("Filter by file", "Фильтровать по файлам"),
            project: t("Project only", "Только весь проект"),
        }),
        [t],
    );
    const [mode, setMode] = useState("native");
    const [editing, editTool] = useState("");
    const [name, id] = useState(""),
        [args, set] = useState(base.args),
        [exe, path] = useState(""),
        [format, select] = useState("json"),
        [sample, input] = useState('[{"message":"Example"}]'),
        [out, result] = useState(""),
        [language, lang] = useState("python"),
        [advanced, json] = useState(JSON.stringify(base, null, 2)),
        [trusted, trust] = useState(false);
    const changeMode = useEvent((value: string) => {
        setMode(value);
        trust(false);
    });
    const fromTemplate = useEvent((v: string) => {
        editTool("");
        const [selectedLanguage, program, parameters] = templates[v];
        id(v === "bunlint" || v === "bunfmt" ? v + "_custom" : v);
        path(program);
        lang(selectedLanguage);
        set(parameters);
        setMode(parameters.includes("{target}") ? "native" : "project");
        setKeys(parameters.map(() => crypto.randomUUID()));
        trust(false);
        const parser =
            v === "shellcheck"
                ? { format: "json", fields: { severity: "level", rule: "code" } }
                : { format: "text" };
        select(parser.format);
        json(
            JSON.stringify(
                {
                    ...base,
                    executable: program,
                    args: parameters,
                    scope: parameters.includes("{target}") ? "native" : "project",
                    parser,
                    findings:
                        v === "pylint"
                            ? Array.from({ length: 15 }, (_, i) => (i + 1) * 2)
                            : v === "tsc"
                              ? [1, 2]
                              : [1],
                },
                null,
                2,
            ),
        );
    });
    function definition() {
        const d = JSON.parse(advanced);
        return {
            ...d,
            scope: mode,
            executable: exe,
            args,
            parser: { ...d.parser, format },
            trusted,
        };
    }
    const load = useEvent((v: string) => {
        editTool(v);
        const d = s.tools[v] as typeof base;
        id(v);
        set(d.args);
        setMode(d.scope ?? (d.args.includes("{target}") ? "native" : "project"));
        setKeys(d.args.map(() => crypto.randomUUID()));
        path(d.executable);
        select(d.parser.format);
        trust(d.trusted);
        json(JSON.stringify(d, null, 2));
    });
    const importText = useEvent(() => {
        try {
            const d = JSON.parse(advanced);
            if (
                !Array.isArray(d.args) ||
                !d.args.every((a: unknown) => typeof a === "string") ||
                !formats.includes(d.parser.format) ||
                typeof d.executable !== "string"
            ) {
                throw Error(t("Invalid tool", "Ошибка описания"));
            }
            set(d.args);
            setMode(d.scope ?? (d.args.includes("{target}") ? "native" : "project"));
            setKeys(d.args.map(() => crypto.randomUUID()));
            path(d.executable);
            select(d.parser.format);
            trust(false);
        } catch (e) {
            result(String(e));
        }
    });
    const test = useEvent(async () => {
        try {
            result(
                JSON.stringify(
                    await api("parse", { sample, parser: definition().parser }),
                    null,
                    2,
                ),
            );
        } catch (e) {
            result(String(e));
        }
    });
    const preview = useEvent(async () => {
        try {
            run(true);
            result(
                JSON.stringify(
                    await api("preview_tool", { project, target, definition: definition() }),
                    null,
                    2,
                ),
            );
        } catch (e) {
            result(String(e));
        } finally {
            run(false);
        }
    });
    const apply = useEvent(() => {
        try {
            if (
                !/^[a-z][a-z0-9_]*$/.test(name) ||
                ["ruff", "ty", "cargo", "clippy", "bunlint", "bunfmt"].includes(name) ||
                !exe
            ) {
                throw Error(
                    t(
                        "Choose a unique lowercase ID and executable",
                        "Укажите уникальный ID строчными буквами и команду",
                    ),
                );
            }
            if (name !== editing && Object.hasOwn(s.tools, name)) {
                throw Error(
                    t(
                        "This ID already exists. Choose Edit tool or enter a different ID.",
                        "Этот ID занят. Выберите «Изменить инструмент» или введите другой ID.",
                    ),
                );
            }
            if (mode === "native" && !args.includes("{target}")) {
                throw Error(
                    t(
                        "Add {target} as a separate argument.",
                        "Добавьте {target} отдельным аргументом.",
                    ),
                );
            }
            if (mode === "filter" && format === "text") {
                throw Error(
                    t(
                        "Filtering requires structured output with file paths.",
                        "Для фильтрации нужен структурированный вывод с путями файлов.",
                    ),
                );
            }
            if (editing && editing === name) {
                save({ tools: { ...s.tools, [name]: definition() } });
                result(t("Tool updated", "Инструмент обновлён"));
                return;
            }
            const key = name + "-standard",
                profile = language + "-standard",
                steps = s.profiles[profile] ?? [];
            save({
                tools: { ...s.tools, [name]: definition() },
                presets: { ...s.presets, [key]: s.presets[key] ?? empty },
                profiles: { ...s.profiles, [profile]: [...new Set([...steps, key])] },
                levels: { ...s.levels, [profile]: s.levels[profile] ?? profile },
            });
            editTool(name);
            result(t("Added to ", "Добавлено в ") + profile);
        } catch (e) {
            result(String(e));
        }
    });
    const append = useEvent(() => {
        trust(false);
        set([...args, ""]);
        setKeys([...keysForArgs, crypto.randomUUID()]);
    });
    const exportText = useEvent(() => {
        try {
            json(JSON.stringify({ ...definition(), trusted: false }, null, 2));
        } catch (e) {
            result(String(e));
        }
    });
    function edit(i: number) {
        return (e: React.ChangeEvent<HTMLInputElement>) => {
            trust(false);
            set(args.map((a, j) => (i === j ? e.target.value : a)));
        };
    }
    function move(i: number) {
        return () => {
            trust(false);
            const ids = [...keysForArgs];
            ids.splice(i - 1, 0, ...ids.splice(i, 1));
            setKeys(ids);
            const a = [...args];
            a.splice(i - 1, 0, ...a.splice(i, 1));
            set(a);
        };
    }
    function remove(i: number) {
        return () => {
            trust(false);
            setKeys(keysForArgs.filter((_, j) => i !== j));
            set(args.filter((_, j) => i !== j));
        };
    }
    const identify = useEvent((e: React.ChangeEvent<HTMLInputElement>) => id(e.target.value));
    const command = useEvent((e: React.ChangeEvent<HTMLInputElement>) => {
        trust(false);
        path(e.target.value);
    });
    const settings = useEvent((e: React.ChangeEvent<HTMLTextAreaElement>) => {
        trust(false);
        json(e.target.value);
    });
    const example = useEvent((e: React.ChangeEvent<HTMLTextAreaElement>) => input(e.target.value));
    const consent = useEvent(() => trust(!trusted));
    const useDraft = useEvent((kind: string, key: string, data: unknown) => {
        const d = kind === "tool" ? (data as typeof base) : { ...definition(), parser: data };
        if (kind === "tool") {
            editTool("");
            id(key);
            set(d.args);
            setMode(d.scope ?? (d.args.includes("{target}") ? "native" : "project"));
            setKeys(d.args.map(() => crypto.randomUUID()));
            path(d.executable);
        }
        select(d.parser.format);
        json(JSON.stringify({ ...d, trusted: false }, null, 2));
        trust(false);
    });
    const keys = Object.keys(s.tools);
    return (
        <>
            <div className="line">
                <Pick
                    label={t("Load a template", "Выбрать шаблон")}
                    value=""
                    items={Object.keys(templates)}
                    set={fromTemplate}
                />
                <small>
                    {t(
                        "Review commands before granting access. ShellCheck and rustfmt need file targets.",
                        "Проверьте команду перед запуском. Для ShellCheck и rustfmt укажите файл.",
                    )}
                </small>
            </div>
            <PackageEditor t={t} apply={useDraft} />
            {keys.length > 0 && (
                <Pick
                    label={t("Edit tool", "Изменить инструмент")}
                    items={keys}
                    value={editing}
                    set={load}
                />
            )}
            <div className="line">
                <div className="field">
                    <label htmlFor="tool-id">{t("Tool ID", "Код инструмента")}</label>
                    <Input id="tool-id" placeholder="my-check" value={name} onChange={identify} />
                </div>
                <div className="field">
                    <label htmlFor="tool-bin">{t("Executable", "Исполняемый файл")}</label>
                    <Input
                        id="tool-bin"
                        placeholder="/usr/local/bin/my-check"
                        value={exe}
                        onChange={command}
                    />
                </div>
                <div className="field">
                    {editing && editing === name ? (
                        <>
                            <small>{t("Profiles", "Профили")}</small>
                            <span>{memberships(s, name).join(", ") || "—"}</span>
                        </>
                    ) : (
                        <>
                            <small>{t("Language", "Язык")}</small>
                            <Pick
                                label={t("Language", "Язык")}
                                value={language}
                                items={languages}
                                set={lang}
                            />
                        </>
                    )}
                </div>
            </div>
            {args.map((a, i) => (
                <div className="line" key={keysForArgs[i]}>
                    <code>{i + 1}</code>
                    <Input
                        aria-label={t("Argument", "Аргумент") + " " + (i + 1)}
                        value={a}
                        onChange={edit(i)}
                    />
                    <Button
                        variant="outline"
                        aria-label={t("Move up", "Переместить выше") + " " + (i + 1)}
                        disabled={!i}
                        onClick={move(i)}
                    >
                        <ArrowUp />
                    </Button>
                    <Button
                        variant="outline"
                        aria-label={t("Remove", "Удалить") + " " + (i + 1)}
                        onClick={remove(i)}
                    >
                        <X />
                    </Button>
                </div>
            ))}
            <Button variant="outline" onClick={append}>
                <Plus />
                {t("Argument", "Аргумент")}
            </Button>
            <pre className="command-preview">
                {[exe, ...args].map((a) => JSON.stringify(a)).join(" ")}
            </pre>
            <Row
                title={t("Check scope", "Область проверки")}
                hint={t(
                    "Native passes selected paths to {target}. Filtering scans the whole project and keeps matching file diagnostics. Project only rejects a path selection.",
                    "Первый режим передаёт пути через {target}. Фильтрация оставляет замечания по выбранным файлам после полной проверки. Последний режим запрещает выбор путей.",
                )}
            >
                <Pick
                    label={t("Check scope", "Область проверки")}
                    value={mode}
                    set={changeMode}
                    items={modes}
                    labels={scopeLabels}
                />
            </Row>
            <Row
                title={t("Parser", "Обработчик")}
                hint={t(
                    "Paste tool output below to test the mapping.",
                    "Вставьте пример вывода для проверки полей.",
                )}
            >
                <Pick label={t("Format", "Формат")} value={format} set={select} items={formats} />
            </Row>
            <textarea
                aria-label={t("Sample output", "Пример вывода")}
                rows={4}
                value={sample}
                onChange={example}
            />
            <Button variant="outline" onClick={test}>
                {t("Test parser", "Проверить обработчик")}
            </Button>
            <details>
                <summary>
                    {t("Advanced · import / export JSON", "Дополнительно · импорт / экспорт JSON")}
                </summary>
                <textarea
                    aria-label={t("Tool configuration", "Настройки инструмента")}
                    rows={12}
                    value={advanced}
                    onChange={settings}
                />
                <div className="line">
                    <Button variant="outline" onClick={importText}>
                        {t("Import", "Импорт")}
                    </Button>
                    <Button variant="outline" onClick={exportText}>
                        {t("Export", "Экспорт")}
                    </Button>
                </div>
            </details>
            <div className="line">
                <label>
                    <input type="checkbox" checked={trusted} onChange={consent} />{" "}
                    {t(
                        "I trust this local command. It can read files.",
                        "Доверяю этой команде. Она может читать файлы.",
                    )}
                </label>
                <Button onClick={apply}>
                    {editing && editing === name
                        ? t("Save changes", "Сохранить изменения")
                        : t("Save to Standard", "Сохранить в Standard")}
                </Button>
            </div>
            <details>
                <summary>{t("Test command in isolation", "Пробный запуск в песочнице")}</summary>
                <div className="line">
                    <Pick
                        label={t("Project", "Проект")}
                        items={Object.keys(s.projects)}
                        value={project}
                        set={choose}
                    />
                    <Input
                        value={target}
                        onChange={editTarget}
                        placeholder={t("Optional relative path", "Относительный путь, если нужен")}
                    />
                    <Button
                        variant="outline"
                        disabled={!trusted || !project || !exe || running}
                        onClick={preview}
                    >
                        {t("Test command", "Проверить команду")}
                    </Button>
                </div>
                <small>
                    {t(
                        "30 second limit. The test skips history and discards its cache.",
                        "Лимит 30 секунд. Пробный запуск не попадает в историю. Кеш удаляется.",
                    )}
                </small>
            </details>
            {out && <pre>{out}</pre>}
        </>
    );
}
export function Profiles({ s, t, save, project }: Props & { project?: string }) {
    const local = project ? s.projects[project] : undefined;
    const profiles = local?.profiles ?? s.profiles;
    const [name, setName] = useState(""),
        [steps, set] = useState<string[]>([]);
    const rename = useEvent((e: React.ChangeEvent<HTMLInputElement>) => setName(e.target.value));
    const append = useEvent((v: string) => set([...steps, v]));
    const apply = useEvent(() => {
        const next = { ...profiles, [name.trim()]: steps };
        if (local && project) {
            save({ projects: { ...s.projects, [project]: { ...local, profiles: next } } });
        } else {
            save({ profiles: next });
        }
        setName("");
        set([]);
    });
    function load(k: string) {
        return () => {
            setName(k);
            set(profiles[k]);
        };
    }
    function move(i: number) {
        return () => {
            const a = [...steps];
            a.splice(i - 1, 0, ...a.splice(i, 1));
            set(a);
        };
    }
    function remove(i: number) {
        return () => set(steps.filter((_, j) => i !== j));
    }
    const available = React.useMemo(
        () =>
            Object.keys(s.presets).filter(
                (k) => !steps.some((v) => v.split("-")[0] === k.split("-")[0]),
            ),
        [s.presets, steps],
    );
    return (
        <>
            {Object.entries(profiles).map(([k, v]) => (
                <Row key={k} title={k} hint={v.join(" → ")}>
                    <Button variant="outline" onClick={load(k)}>
                        {t("Edit", "Изменить")}
                    </Button>
                </Row>
            ))}
            <div className="line">
                <Input
                    placeholder={t("Profile name", "Название профиля")}
                    value={name}
                    onChange={rename}
                />
                <Pick
                    label={t("Add step", "Добавить шаг")}
                    value=""
                    items={available}
                    set={append}
                />
                <Button disabled={!name.trim() || !steps.length} onClick={apply}>
                    {t("Save", "Сохранить")}
                </Button>
            </div>
            {steps.map((k, i) => (
                <Row title={k} key={k}>
                    <span>
                        <Button
                            variant="outline"
                            aria-label={t("Move up", "Переместить выше") + " " + (i + 1)}
                            disabled={!i}
                            onClick={move(i)}
                        >
                            <ArrowUp />
                        </Button>
                        <Button
                            variant="outline"
                            aria-label={t("Remove", "Удалить") + " " + (i + 1)}
                            onClick={remove(i)}
                        >
                            <X />
                        </Button>
                    </span>
                </Row>
            ))}
        </>
    );
}
