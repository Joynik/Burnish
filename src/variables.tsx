import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { Row } from "./fields";
import type { Strings, Translate } from "./model";

const empty: Strings = {};
const reserved = new Set([
    "config",
    "temp",
    "cache",
    "project",
    "venv",
    "python",
    "profile",
    "target",
    "__proto__",
    "constructor",
    "prototype",
]);
export function Variables({
    values = empty,
    t,
    change,
}: {
    values?: Strings;
    t: Translate;
    change: (v: Strings) => void;
}) {
    const [key, rename] = useState(""),
        [value, edit] = useState("");
    const nameChanged = useEvent((e: React.ChangeEvent<HTMLInputElement>) =>
        rename(e.target.value),
    );
    const valueChanged = useEvent((e: React.ChangeEvent<HTMLInputElement>) => edit(e.target.value));
    const add = useEvent(() => {
        change({ ...values, [key]: value });
        rename("");
        edit("");
    });
    function load(k: string) {
        return () => {
            rename(k);
            edit(values[k]);
        };
    }
    function remove(k: string) {
        return () => {
            const next = { ...values };
            delete next[k];
            change(next);
        };
    }
    return (
        <details>
            <summary>{t("Command variables", "Переменные команды")}</summary>
            <small>
                {t(
                    "Use {name} in arguments or config text. Tool values override project values, then global defaults. Keep secrets out.",
                    "Используйте {name} в аргументах и настройках. Значение инструмента имеет приоритет над проектным, проектное — над общим. Не вводите секреты.",
                )}
            </small>
            {Object.entries(values).map(([k, v]) => (
                <Row key={k} title={"{" + k + "}"} hint={v}>
                    <Button variant="outline" onClick={load(k)}>
                        {t("Edit", "Изменить")}
                    </Button>
                    <Button variant="outline" onClick={remove(k)}>
                        {t("Remove", "Удалить")}
                    </Button>
                </Row>
            ))}
            <div className="line">
                <Input value={key} onChange={nameChanged} placeholder={t("Name", "Имя")} />
                <Input value={value} onChange={valueChanged} placeholder={t("Value", "Значение")} />
                <Button
                    disabled={!/^[a-zA-Z_][a-zA-Z_0-9]*$/.test(key) || reserved.has(key)}
                    onClick={add}
                >
                    {t("Save", "Сохранить")}
                </Button>
            </div>
        </details>
    );
}
