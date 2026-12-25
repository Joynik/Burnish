import * as React from "react";
import { useEffect, useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { useEvent } from "./event";
import { Pick, Row } from "./fields";
import { api, type Preset, type Translate } from "./model";
type Rule = { code: string; group: string; en: string; ru?: string; url: string; preview: boolean };
type Pack = { upstream: string; version: string; rules: Rule[] };
const russian: Record<string, string> = {
    F401: "Импорт не используется",
    F821: "Имя не определено",
    F841: "Локальная переменная не используется",
    I001: "Нарушен порядок импортов",
    E501: "Строка превышает заданную длину",
    B006: "Изменяемое значение по умолчанию сохраняется между вызовами функции",
    "invalid-assignment": "Тип значения не соответствует объявленному типу",
    "invalid-argument-type": "Тип аргумента не соответствует параметру функции",
    needless_return: "Последнее выражение уже возвращает значение",
    redundant_clone: "Копия объекта не нужна",
};
export function Catalog({
    tool,
    p,
    t,
    change,
}: {
    tool: string;
    p: Preset;
    t: Translate;
    change: (patch: Partial<Preset>) => void;
}) {
    const [pack, load] = useState<Pack>(),
        [q, search] = useState(""),
        [group, select] = useState(""),
        [page, move] = useState(0),
        [error, fail] = useState(""),
        [text, edit] = useState("");
    useEffect(() => {
        let live = true;
        api<Pack>("catalog", tool)
            .then((data) => {
                if (live) {
                    load(data);
                }
                return data;
            })
            .catch((e) => fail(String(e)));
        return () => {
            live = false;
        };
    }, [tool]);
    const all = t("All groups", "Все группы");
    const groups = React.useMemo(
        () => [all, ...new Set(pack?.rules.map((r) => r.group))],
        [pack, all],
    );
    const enabled = (r: Rule) =>
        p.rules.some(
            (x) =>
                x === r.code ||
                x === "all" ||
                (tool === "ruff" && r.code.startsWith(x)) ||
                x === r.group,
        ) && !p.ignore.includes(r.code);
    const filtered =
        pack?.rules.filter(
            (r) =>
                (!group || r.group === group) &&
                [r.code, r.en, r.ru, russian[r.code], r.group]
                    .join(" ")
                    .toLowerCase()
                    .includes(q.toLowerCase()),
        ) ?? [];
    const updateSearch = useEvent((e: React.ChangeEvent<HTMLInputElement>) => {
        search(e.target.value);
        move(0);
    });
    const pick = useEvent((v: string) => {
        select(v === all ? "" : v);
        move(0);
    });
    const forward = useEvent(() => move(page + 1)),
        back = useEvent(() => move(page - 1));
    const importPack = useEvent((e: React.ChangeEvent<HTMLTextAreaElement>) =>
        edit(e.target.value),
    );
    function install(rollback: boolean) {
        return async () => {
            try {
                const data = await api<Pack>("update_catalog", {
                    tool,
                    text: rollback ? null : text,
                });
                load(data);
                fail("");
                edit("");
                move(0);
                select("");
            } catch (e) {
                fail(String(e));
            }
        };
    }
    function toggle(r: Rule) {
        return (on: boolean) => {
            const rules = p.rules.filter((x) => x !== r.code),
                ignore = p.ignore.filter((x) => x !== r.code);
            if (on) {
                rules.push(r.code);
            } else {
                ignore.push(r.code);
            }
            change({ rules, ignore });
        };
    }
    return (
        <>
            {error && <pre>{error}</pre>}
            {pack && (
                <>
                    <Row
                        title={pack.upstream}
                        hint={
                            t("Catalog", "Каталог") + " " + pack.version + " · " + filtered.length
                        }
                    />
                    <div className="line">
                        <Input
                            value={q}
                            placeholder={t("Search rules", "Поиск правил")}
                            onChange={updateSearch}
                        />
                        <Pick label={all} items={groups} value={group || all} set={pick} />
                    </div>
                    {filtered.slice(page * 30, page * 30 + 30).map((r) => (
                        <Row
                            key={r.code}
                            title={r.code + " · " + r.group + (r.preview ? " · Preview" : "")}
                            hint={t(r.en, r.ru ?? russian[r.code] ?? r.en)}
                        >
                            <Switch
                                aria-label={r.code}
                                checked={enabled(r)}
                                disabled={p.project_mode || (r.preview && !p.preview)}
                                onCheckedChange={toggle(r)}
                            />
                        </Row>
                    ))}
                    <div className="line">
                        <Button variant="outline" disabled={!page} onClick={back}>
                            ←
                        </Button>
                        {page + 1}
                        <Button
                            variant="outline"
                            disabled={(page + 1) * 30 >= filtered.length}
                            onClick={forward}
                        >
                            →
                        </Button>
                    </div>
                    <details>
                        <summary>
                            {t("Local catalog update", "Локальное обновление каталога")}
                        </summary>
                        <textarea
                            value={text}
                            onChange={importPack}
                            placeholder={t(
                                "Paste trusted catalog JSON",
                                "Вставьте JSON проверенного каталога",
                            )}
                        />
                        <div className="line">
                            <Button disabled={!text} onClick={install(false)}>
                                {t("Apply", "Применить")}
                            </Button>
                            <Button variant="outline" onClick={install(true)}>
                                {t("Roll back", "Откатить")}
                            </Button>
                        </div>
                    </details>
                </>
            )}
        </>
    );
}
