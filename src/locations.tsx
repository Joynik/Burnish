import { Check, CircleCheck, CircleDashed, FolderOpen, Pencil, RotateCcw, X } from "lucide-react";
import * as React from "react";
import { useEffect, useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { api, pick, type Save, type Settings, type Strings, type Translate } from "./model";

interface Locations {
    root: string;
    tools: Strings;
}
export function useLocations(paths: Strings) {
    const [locations, set] = useState<Locations>();
    const [error, fail] = useState("");
    useEffect(() => {
        let active = true;
        api<Locations>("locations", paths)
            .then((data) => {
                if (active) {
                    set(data);
                    fail("");
                }
                return data;
            })
            .catch((e) => {
                if (active) {
                    fail(String(e));
                }
            });
        return () => {
            active = false;
        };
    }, [paths]);
    return { locations, error };
}
type Props = { s: Settings; t: Translate; save: Save };
const tools = ["ruff", "ty", "cargo", "clippy", "bunlint", "bunfmt", "uv", "mise"];
const names = ["Ruff", "ty", "Cargo", "Clippy", "Bun lint", "Bun fmt", "uv", "mise"];
export function ToolLocations({ s, t, save }: Props) {
    const { locations, error } = useLocations(s.paths);
    const [editing, edit] = useState("");
    const [value, set] = useState("");
    function start(id: string) {
        return () => {
            edit(id);
            set(s.paths[id] || locations?.tools?.[id] || "");
        };
    }
    function apply(id: string, path: string) {
        return () => {
            save({ paths: { ...s.paths, [id]: path.trim() } });
            edit("");
        };
    }
    const cancel = useEvent(() => edit(""));
    const change = useEvent((e: React.ChangeEvent<HTMLInputElement>) => set(e.target.value));
    return (
        <>
            <p className="description">
                {t(
                    "Global executables. A path selected in a project takes priority.",
                    "Общие пути к программам. Путь, выбранный в проекте, имеет приоритет.",
                )}
            </p>
            {error && <pre role="alert">{error}</pre>}
            {tools.map((id, i) => {
                const resolved = locations?.tools?.[id];
                const path = s.paths[id];
                const reset = t("Detect automatically", "Найти автоматически");
                const title = t("Change path", "Изменить путь") + " · " + names[i];
                return (
                    <section key={id} className="tool-location">
                        <div className="tool-label">
                            <b>{names[i]}</b>
                            <small>
                                {path ? t("Manual", "Вручную") : t("Automatic", "Автопоиск")}
                            </small>
                        </div>
                        {editing === id ? (
                            <>
                                <Input
                                    aria-label={title}
                                    value={value}
                                    onChange={change}
                                    placeholder="/usr/local/bin/…"
                                />
                                <div className="icon-actions">
                                    <Button
                                        title={t("Save", "Сохранить")}
                                        aria-label={t("Save", "Сохранить")}
                                        disabled={!value.trim().startsWith("/")}
                                        onClick={apply(id, value)}
                                    >
                                        <Check />
                                    </Button>
                                    <Button
                                        variant="outline"
                                        title={t("Cancel", "Отмена")}
                                        aria-label={t("Cancel", "Отмена")}
                                        onClick={cancel}
                                    >
                                        <X />
                                    </Button>
                                </div>
                            </>
                        ) : (
                            <>
                                <div className="resolution">
                                    <span className={resolved ? "found" : "missing"}>
                                        {resolved ? <CircleCheck /> : <CircleDashed />}
                                        {!locations
                                            ? t("Searching…", "Поиск…")
                                            : resolved
                                              ? t("Found", "Найден")
                                              : t("Not found", "Не найден")}
                                    </span>
                                    <code title={resolved || path}>
                                        {resolved ||
                                            path ||
                                            t(
                                                "Specify the executable path",
                                                "Укажите путь к программе",
                                            )}
                                    </code>
                                </div>
                                <div className="icon-actions">
                                    {path && (
                                        <Button
                                            variant="ghost"
                                            aria-label={reset}
                                            title={reset}
                                            onClick={apply(id, "")}
                                        >
                                            <RotateCcw />
                                        </Button>
                                    )}
                                    <Button
                                        variant="outline"
                                        title={title}
                                        aria-label={title}
                                        onClick={start(id)}
                                    >
                                        <Pencil />
                                    </Button>
                                </div>
                            </>
                        )}
                    </section>
                );
            })}
        </>
    );
}
export function FolderSetting({
    s,
    t,
    save,
    root,
    kind,
}: { root?: string; kind: "cache" | "temporary" } & Props) {
    const [error, fail] = useState("");
    const choose = useEvent(async () => {
        try {
            const path = await pick();
            if (path) {
                save({ [kind]: path });
            }
            fail("");
        } catch (e) {
            fail(String(e));
        }
    });
    const reset = useEvent(() => save({ [kind]: "" }));
    const fallback = root ? root + "/" + kind : "…";
    const path = s[kind] || fallback;
    return (
        <section className="folder-setting">
            <b>
                {kind === "cache"
                    ? t("Tool cache folder", "Папка кеша инструментов")
                    : t("Temporary checks folder", "Папка временных файлов")}
            </b>
            <small>
                {kind === "cache"
                    ? t(
                          "Reusable files that speed up future checks.",
                          "Здесь инструменты сохраняют данные для ускорения повторных проверок.",
                      )
                    : t(
                          "Burnish removes each run’s working files when it finishes.",
                          "После проверки Burnish удаляет её рабочие файлы.",
                      )}
            </small>
            <div className="folder-path">
                <code title={path}>{path}</code>
                <Button variant="outline" onClick={choose}>
                    <FolderOpen />
                    {t("Choose folder", "Выбрать папку")}
                </Button>
                {s[kind] && (
                    <Button variant="ghost" onClick={reset} title={fallback}>
                        {t("Reset", "Сбросить")}
                    </Button>
                )}
            </div>
            {error && <pre role="alert">{error}</pre>}
        </section>
    );
}
