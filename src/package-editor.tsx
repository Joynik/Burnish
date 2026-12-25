import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { ConfirmAction, Pick } from "./fields";
import { api, type Translate } from "./model";

type Data = { issuer: string; version: string; data: unknown };
const kinds = ["tool", "parser"];
export function PackageEditor({
    t,
    apply,
}: {
    t: Translate;
    apply: (kind: string, id: string, data: unknown) => void;
}) {
    const [kind, select] = useState("tool"),
        [id, name] = useState(""),
        [text, edit] = useState(""),
        [error, fail] = useState(""),
        [preview, show] = useState<{ key: string; value: Data }>();
    const key = JSON.stringify([kind, id, text]);
    const change = useEvent((e: React.ChangeEvent<HTMLTextAreaElement>) => edit(e.target.value));
    const identify = useEvent((e: React.ChangeEvent<HTMLInputElement>) => name(e.target.value));
    function invoke(action: string) {
        return async () => {
            try {
                fail("");
                const value = await api<Data | null>("editor_package", { kind, id, text, action });
                if (!value) {
                    show(undefined);
                    fail(t("No active package", "Нет активного пакета"));
                    return;
                }
                if (action === "preview") {
                    show({ key, value });
                    return;
                }
                apply(kind, id, value.data);
                show(undefined);
                edit("");
            } catch (e) {
                fail(String(e));
                show(undefined);
            }
        };
    }
    return (
        <details>
            <summary>{t("Signed packages", "Подписанные пакеты")}</summary>
            <small>
                {t(
                    "Use tool for a command or parser for output rules. Installation opens an untrusted draft.",
                    "Выберите tool для команды или parser для разбора вывода. После установки откроется черновик без права запуска.",
                )}
            </small>
            <div className="line">
                <Pick
                    label={t("Package type", "Тип пакета")}
                    value={kind}
                    items={kinds}
                    set={select}
                />
                <Input placeholder={t("Package ID", "Код пакета")} value={id} onChange={identify} />
                <Button disabled={!id} variant="outline" onClick={invoke("load")}>
                    {t("Load active", "Загрузить текущий")}
                </Button>
            </div>
            <textarea
                value={text}
                onChange={change}
                placeholder={t("Signed JSON", "Подписанный JSON")}
            />
            <div className="line">
                <Button disabled={!id || !text} onClick={invoke("preview")}>
                    {t("Verify and review", "Проверить подпись и содержимое")}
                </Button>
                <ConfirmAction
                    t={t}
                    action={invoke("rollback")}
                    label={t("Roll back", "Откатить")}
                    message={t("Restore the previous package?", "Вернуть предыдущий пакет?")}
                />
            </div>
            {error && <pre>{error}</pre>}
            {preview?.key === key && (
                <>
                    <pre>{JSON.stringify(preview.value, null, 2)}</pre>
                    <Button onClick={invoke("install")}>
                        {t("Install and edit", "Установить и редактировать")}
                    </Button>
                </>
            )}
        </details>
    );
}
