import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { useEvent } from "./event";
import { Row } from "./fields";
import { api, pick, type Save, type Settings, type Translate } from "./model";
export function Repository({ s, save, t }: { s: Settings; save: Save; t: Translate }) {
    const [text, show] = useState(""),
        [next, step] = useState(""),
        [status, report] = useState(""),
        [busy, wait] = useState(false);
    const [changed, mark] = useState<boolean>();
    React.useEffect(() => {
        let mounted = true;
        if (!busy && s.repository) {
            api<boolean>("local_changes", s)
                .then((v) => {
                    if (mounted) {
                        mark(v);
                    }
                    return v;
                })
                .catch((e) => {
                    if (mounted) {
                        mark(undefined);
                        report(String(e));
                    }
                });
        }
        return () => {
            mounted = false;
        };
    }, [s, busy]);
    const choose = useEvent(async () => {
        const repository = await pick();
        if (repository) {
            save({ repository });
            show("");
            step("");
        }
    });
    function act(action: string) {
        return async () => {
            try {
                wait(true);
                report("");
                if (action === "import") {
                    save(await api<Settings>("git", { action, expected: text }));
                    step("");
                    show("");
                    return;
                }
                const result = await api<string>("git", { action, expected: text });
                if (action === "push") {
                    report(result);
                    step("");
                    show("");
                } else {
                    show(result);
                    step(action === "preview" ? "push" : "import");
                }
            } catch (e) {
                report(String(e));
            } finally {
                wait(false);
            }
        };
    }
    return (
        <>
            <Row
                title={s.repository || t("Dedicated Git repository", "Отдельный репозиторий Git")}
                hint={t(
                    "Use a trusted repository containing only burnish.toml. Review the file before sending it to origin.",
                    "Укажите доверенный репозиторий только с burnish.toml. Проверьте содержимое перед отправкой в origin.",
                )}
            >
                <Button variant="outline" onClick={choose}>
                    {t("Choose", "Выбрать")}
                </Button>
            </Row>
            {s.repository && (
                <div className="line">
                    <Button disabled={busy} variant="outline" onClick={act("preview")}>
                        {t("Review export", "Проверить экспорт")}
                    </Button>
                    <Button disabled={busy} variant="outline" onClick={act("pull")}>
                        {t("Pull and review", "Получить и проверить")}
                    </Button>
                </div>
            )}
            {s.repository && changed !== undefined && (
                <small>
                    {changed
                        ? t(
                              "Local settings differ from burnish.toml",
                              "Локальные настройки отличаются от burnish.toml",
                          )
                        : t(
                              "Local settings match burnish.toml",
                              "Локальные настройки совпадают с burnish.toml",
                          )}
                </small>
            )}
            {status && <pre>{status}</pre>}
            {next && (
                <>
                    <pre>{text}</pre>
                    <Button disabled={busy} onClick={act(next)}>
                        {next === "push"
                            ? t("Commit and push to origin", "Создать коммит и отправить в origin")
                            : t(
                                  "Import without replacing local profiles",
                                  "Добавить без замены локальных профилей",
                              )}
                    </Button>
                </>
            )}
        </>
    );
}
