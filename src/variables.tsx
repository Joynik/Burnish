import { Braces, Plus } from "lucide-react";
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
        <details className="variables">
            <summary>
                <Braces />
                {t("Command variables", "Переменные команды")}
                <span className="count">{Object.keys(values).length}</span>
            </summary>
            <div className="variable-body">
                <small>
                    {t(
                        "Use {name} in arguments or config text. Tool values override project values, then global defaults. Keep secrets out.",
                        "Используйте {name} в аргументах и настройках. Значение инструмента имеет приоритет над проектным, проектное — над общим. Не вводите секреты.",
                    )}
                </small>
                <div className="example">
                    <small>{t("Example", "Пример")}</small>
                    <code>{"{src} → ./src"}</code>
                </div>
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
                    <div className="field">
                        <small>{t("Name", "Имя")}</small>
                        <Input
                            aria-label={t("Name", "Имя")}
                            value={key}
                            onChange={nameChanged}
                            placeholder="src"
                        />
                    </div>
                    <div className="field">
                        <small>{t("Value", "Значение")}</small>
                        <Input
                            aria-label={t("Value", "Значение")}
                            value={value}
                            onChange={valueChanged}
                            placeholder="./src"
                        />
                    </div>
                    <Button
                        disabled={!/^[a-zA-Z_][a-zA-Z_0-9]*$/.test(key) || reserved.has(key)}
                        onClick={add}
                    >
                        {Object.hasOwn(values, key) ? (
                            t("Save", "Сохранить")
                        ) : (
                            <>
                                <Plus />
                                {t("Add", "Добавить")}
                            </>
                        )}
                    </Button>
                </div>
            </div>
        </details>
    );
}
