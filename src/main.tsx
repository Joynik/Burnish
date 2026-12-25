import {
    ArrowUpRight,
    Boxes,
    Folder,
    Info,
    Play,
    Plus,
    ScanLine,
    Settings2,
    Trash2,
} from "lucide-react";
import * as React from "react";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";

import { Jobs } from "./agents";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { Explanation, ProjectSettings } from "./controls";
import { useEvent } from "./event";
import { ConfirmAction, Help, Pick, Row } from "./fields";
import { api, levels, pick, type Run, type Save, type Settings, translator } from "./model";
import { Preferences, Tools } from "./pages";
import { accent, colors } from "./palette";
import { Results } from "./results";
import { defaults, ReviewOptions, selectionFor } from "./review-options";
import { LanguageScope } from "./scope";
const noLanguages: string[] = [];
const removeIcon = <Trash2 />;
function App({ initial }: { initial: Settings }) {
    const [options, configure] = useState(defaults);
    const [s, update] = useState(initial),
        [page, go] = useState(0),
        [project, choose] = useState(Object.keys(s.projects)[0] ?? ""),
        [level, setLevel] = useState("standard"),
        [lang, language] = useState<string[]>([]),
        [doctor, toggle] = useState(true),
        [busy, pending] = useState(false),
        [error, fail] = useState(""),
        [run, show] = useState<Run>(),
        [plan, explain] = useState("");
    const t = translator(s),
        projects = Object.keys(s.projects),
        queue = useRef(Promise.resolve()),
        latestSave = useRef(0),
        saveError = useRef("");
    useEffect(() => {
        document.documentElement.className = s.dark ? "dark" : "";
        document.documentElement.lang = s.language;
        document.documentElement.style.setProperty("--primary", accent(s.color, s.dark));
    }, [s]);
    const generation = useRef(0);
    const dialog = useRef<HTMLDialogElement>(null);
    useEffect(() => {
        const element = dialog.current;
        if (plan && element && !element.open) {
            element.showModal();
        }
        return () => element?.close();
    }, [plan]);
    const save: Save = (patch) => {
        const next = { ...s, ...patch };
        update(next);
        const ticket = ++latestSave.current;
        queue.current = queue.current
            .then(async () => {
                if (ticket === latestSave.current) {
                    await api("save", next);
                    saveError.current = "";
                    fail("");
                }
                return undefined;
            })
            .catch((e) => {
                saveError.current = String(e);
                fail(saveError.current);
            });
    };
    function select(path: string) {
        generation.current++;
        pending(false);
        explain("");
        choose(path);
        configure(defaults);
        scope("");
        chooseProfile("");
        language([]);
        show(undefined);
        go(0);
    }
    async function add() {
        const path = await pick();
        if (!path) {
            return;
        }
        if (!projects.includes(path)) {
            const languages = await api<string[]>("languages", path);
            save({
                projects: {
                    ...s.projects,
                    [path]: { languages, paths: {}, profiles: {}, levels: {}, variables: {} },
                },
            });
        }
        select(path);
    }
    async function check(preview = false, probe = false) {
        const request = ++generation.current;
        pending(true);
        fail("");
        try {
            await queue.current;
            if (request !== generation.current) {
                return;
            }
            if (saveError.current) {
                throw Error(saveError.current);
            }
            const req = {
                level,
                project,
                lang: profile && profile !== "—" ? null : lang.join(",") || null,
                no_doctor: !doctor,
                ...selectionFor(options),
                path:
                    !options.scope && target
                        ? target
                              .split(",")
                              .map((v) => v.trim())
                              .filter(Boolean)
                        : [],
                profile: profile && profile !== "—" ? profile : null,
            };
            if (preview) {
                const data = await api(probe ? "doctor" : "explain", req);
                if (request === generation.current) {
                    explain(JSON.stringify(data, null, 2));
                }
            } else {
                const result = await api<Run>("check", req);
                if (request === generation.current) {
                    show(result);
                }
            }
        } catch (e) {
            if (request === generation.current) {
                fail(String(e));
            }
        } finally {
            if (request === generation.current) {
                pending(false);
            }
        }
    }
    const [target, scope] = useState(""),
        [profile, chooseProfile] = useState("");
    const editTarget = useEvent((e: React.ChangeEvent<HTMLInputElement>) => scope(e.target.value));
    const profileList = React.useMemo(
        () => ["—", ...Object.keys({ ...s.profiles, ...s.projects[project]?.profiles })],
        [s.profiles, s.projects, project],
    );
    const names = [
        t("Checks", "Проверки"),
        t("Projects", "Проекты"),
        t("Tools", "Инструменты"),
        t("Settings", "Настройки"),
    ];
    const addProject = useEvent(() => {
        return add().catch((e) => fail(String(e)));
    });
    const addButton = (
        <Button onClick={addProject}>
            <Plus />
            {t("Add project", "Добавить проект")}
        </Button>
    );
    const showPlan = useEvent(() => {
        return check(true);
    });
    const inspect = useEvent(() => check(true, true));
    const startCheck = useEvent(() => {
        return check();
    });
    const refreshRun = useEvent((next: Run) =>
        show((previous) =>
            previous?.id === next.id && previous.project === next.project ? next : previous,
        ),
    );
    const invalidate = useEvent((path: string) =>
        show((previous) => (previous?.project === path ? undefined : previous)),
    );
    const openSavedRun = useEvent((r: Run) => {
        select(r.project);
        show(r);
    });
    const trust = useEvent((tool: string, path: string) => {
        const current = s.projects[project] ?? {
            languages: [],
            paths: {},
            profiles: {},
            levels: {},
            variables: {},
        };
        save({
            projects: {
                ...s.projects,
                [project]: { ...current, paths: { ...current.paths, [tool]: path } },
            },
        });
        explain("");
    });
    const closePlan = useEvent(() => {
        generation.current++;
        pending(false);
        return explain("");
    });
    function openSection(i: number) {
        return () => {
            return go(i);
        };
    }
    function removeProject(p: string) {
        return () => {
            const remaining = { ...s.projects };
            delete remaining[p];
            save({ projects: remaining });
            if (project === p) {
                select(Object.keys(remaining)[0] ?? "");
                go(1);
            }
        };
    }
    function openProject(p: string) {
        return () => {
            return select(p);
        };
    }
    return (
        <>
            <header>
                <strong>
                    <svg viewBox="0 0 100 100" aria-hidden="true">
                        <rect width="100" height="100" rx="22" fill="#f43206" />
                        <path
                            fill="#fff8e8"
                            fillRule="evenodd"
                            d="M21 13H57C83 13 83 44 61 47C89 49 90 87 60 87H21Z M37 76C10 47 60 40 49 16C61 23 65 37 55 47Q50 52 49 56Q47 49 52 41C39 50 25 56 37 76Z"
                        />
                        <path fill="#161517" d="M37 69L42 64L48 70L63 55L68 60L48 80Z" />
                    </svg>
                    Burnish
                </strong>
                <nav>
                    {names.map((name, i) => {
                        const Icon = [ScanLine, Folder, Boxes, Settings2][i];

                        return (
                            <Button
                                variant="ghost"
                                aria-pressed={page === i}
                                key={name}
                                onClick={openSection(i)}
                            >
                                <Icon />
                                {name}
                            </Button>
                        );
                    })}
                </nav>
            </header>
            <main key={page}>
                <Jobs t={t} />
                {error && <pre role="alert">{error}</pre>}
                {page === 0 ? (
                    project ? (
                        <>
                            <section className="launch">
                                <div className="flexline">
                                    <div className="project-name">
                                        <h1>{project.split("/").pop()}</h1>
                                        <small title={project}>{project}</small>
                                    </div>
                                    <div className="line">
                                        <LanguageScope
                                            value={lang}
                                            set={language}
                                            detected={s.projects[project]?.languages ?? noLanguages}
                                            t={t}
                                            explicit={!!profile && profile !== "—"}
                                        />
                                        <Pick
                                            label={t("Level", "Уровень")}
                                            items={levels}
                                            value={level}
                                            set={setLevel}
                                        />
                                        <Button
                                            variant="outline"
                                            title={t(
                                                "Effective configuration",
                                                "Итоговые настройки",
                                            )}
                                            disabled={busy}
                                            onClick={showPlan}
                                        >
                                            <Info />
                                        </Button>
                                        <Button disabled={busy} onClick={startCheck}>
                                            <Play />
                                            {busy
                                                ? t("Checking…", "Проверка…")
                                                : t("Run checks", "Запустить")}
                                        </Button>
                                    </div>
                                </div>
                                <div className="options">
                                    <div className="doctor">
                                        <Switch
                                            id="doctor"
                                            checked={doctor}
                                            onCheckedChange={toggle}
                                        />
                                        <label htmlFor="doctor">
                                            {t(
                                                "Doctor before checks",
                                                "Диагностика перед запуском",
                                            )}
                                        </label>
                                        <Help
                                            text={t(
                                                "Check tools, paths and settings first. This resets when you reopen Burnish.",
                                                "Проверить инструменты, пути и настройки. При следующем открытии Burnish эта опция снова включится.",
                                            )}
                                        />
                                    </div>
                                    <details>
                                        <summary>
                                            {t(
                                                "Git, profile and quality",
                                                "Git, профиль и качество",
                                            )}
                                        </summary>
                                        <div className="target-fields">
                                            <div className="field">
                                                <label htmlFor="targets">
                                                    {t("Files or folders", "Файлы или папки")}
                                                </label>
                                                <Input
                                                    id="targets"
                                                    disabled={options.scope > 0}
                                                    placeholder={t(
                                                        "Paths separated by commas",
                                                        "Пути через запятую",
                                                    )}
                                                    value={target}
                                                    onChange={editTarget}
                                                />
                                            </div>
                                            <div className="field">
                                                <small>
                                                    {t("Override profile", "Заменить профиль")}
                                                </small>
                                                <Pick
                                                    label={t("Explicit profile", "Явный профиль")}
                                                    items={profileList}
                                                    value={profile || "—"}
                                                    set={chooseProfile}
                                                />
                                            </div>
                                        </div>
                                        <ReviewOptions
                                            o={options}
                                            set={configure}
                                            project={project}
                                            t={t}
                                        />
                                    </details>
                                </div>
                            </section>
                            {busy && <div className="progress" />}
                            {!run && !busy && (
                                <section className="ready">
                                    <ScanLine />
                                    <h3>{t("Ready to check", "Всё готово к проверке")}</h3>
                                    <small>
                                        {t(
                                            "Run checks to see diagnostics for this project.",
                                            "Запустите проверку, чтобы увидеть результаты для этого проекта.",
                                        )}
                                    </small>
                                </section>
                            )}
                            {run && <Results refresh={refreshRun} key={run.id} run={run} t={t} />}
                        </>
                    ) : (
                        <section className="welcome">
                            <Folder />
                            <h1>{t("Choose a project", "Выберите проект")}</h1>
                            <p>
                                {t(
                                    "Select a trusted local folder to run offline checks.",
                                    "Выберите доверенную папку для локальной проверки.",
                                )}
                            </p>
                            {addButton}
                        </section>
                    )
                ) : page === 1 ? (
                    <>
                        <div className="flexline">
                            <h1>{names[1]}</h1>
                            {addButton}
                        </div>
                        {projects.map((p) => {
                            return (
                                <section className="project-card" key={p}>
                                    <Row
                                        title={p.split("/").pop()}
                                        hint={p + " · " + s.projects[p].languages.join(", ")}
                                    >
                                        <Button variant="outline" onClick={openProject(p)}>
                                            <ArrowUpRight />
                                            {t("Open", "Открыть")}
                                        </Button>
                                        {!busy && (
                                            <ConfirmAction
                                                t={t}
                                                icon={removeIcon}
                                                action={removeProject(p)}
                                                label={t("Remove from list", "Убрать из списка")}
                                                message={t(
                                                    "Remove project settings? Files and history will stay.",
                                                    "Удалить настройки проекта? Файлы и история сохранятся.",
                                                )}
                                            />
                                        )}
                                    </Row>
                                    <ProjectSettings
                                        invalidate={invalidate}
                                        {...{ s, t, save }}
                                        path={p}
                                    />
                                </section>
                            );
                        })}
                    </>
                ) : page === 2 ? (
                    <Tools {...{ s, t, save }} />
                ) : (
                    <Preferences
                        invalidate={invalidate}
                        {...{ s, t, save, colors }}
                        open={openSavedRun}
                    />
                )}
                {plan && (
                    <dialog
                        ref={dialog}
                        className="overlay"
                        aria-labelledby="plan-heading"
                        onCancel={closePlan}
                    >
                        <article>
                            <div className="flexline">
                                <h3 id="plan-heading">
                                    {t("Effective configuration", "Итоговые настройки")}
                                </h3>
                                <Button variant="outline" disabled={busy} onClick={inspect}>
                                    {t("Check versions", "Проверить версии")}
                                </Button>
                                <Button onClick={closePlan}>{t("Close", "Закрыть")}</Button>
                            </div>
                            <Explanation trust={trust} text={plan} t={t} />
                        </article>
                    </dialog>
                )}
            </main>
        </>
    );
}
const root = createRoot(document.getElementById("root")!);
api<Settings>("load")
    .then((initial) => root.render(<App initial={initial} />))
    .catch((e) => root.render(<pre>{String(e)}</pre>));
