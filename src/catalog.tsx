import { Info } from "lucide-react";
import * as React from "react";
import { useEffect, useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { useEvent } from "./event";
import { ConfirmAction, Pick, Row } from "./fields";
import { api, type Preset, type Translate } from "./model";
import { selection } from "./rule-selection";
import { topicNames, topics } from "./topics";
type Rule = { code: string; group: string; en: string; ru?: string; url: string; preview: boolean };
type Diff = {
    issuer: string;
    locale?: string;
    from: string;
    to: string;
    upstream: string;
    added: string[];
    removed: string[];
    changed: string[];
};
type Pack = { upstream: string; version: string; rules: Rule[] };
export function Catalog({
    tool,
    p,
    parent,
    t,
    change,
}: {
    tool: string;
    p: Preset;
    parent?: Preset;
    t: Translate;
    change: (patch: Partial<Preset>) => void;
}) {
    const [pack, load] = useState<Pack>(),
        [q, search] = useState(""),
        [topic, setTopic] = useState(0),
        [group, select] = useState(""),
        [state, setState] = useState(0),
        [page, move] = useState(0),
        [error, fail] = useState(""),
        [text, edit] = useState(""),
        [review, show] = useState<{ source: string; diff: Diff }>();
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
    const names = React.useMemo(() => topicNames(t), [t]);
    const tagged = React.useMemo(
        () => pack?.rules.map((rule) => ({ rule, ids: topics(rule) })) ?? [],
        [pack],
    );
    const byTopic = React.useMemo(
        () =>
            tagged
                .filter((entry) => !topic || entry.ids.includes(topic))
                .map((entry) => entry.rule),
        [tagged, topic],
    );
    const chooseTopic = useEvent((v: string) => {
        setTopic(names.indexOf(v));
        move(0);
    });
    const filters = React.useMemo(
        () => [
            t("All rules", "Все правила"),
            t("Selected", "Выбранные"),
            t("Unselected", "Остальные"),
            t("Preview", "Экспериментальные"),
        ],
        [t],
    );
    const filterState = useEvent((v: string) => {
        setState(filters.indexOf(v));
        move(0);
    });
    const enabled = selection(tool, p, parent);
    const filtered =
        byTopic.filter(
            (r) =>
                (!group || r.group === group) &&
                (!state || (state === 3 ? r.preview : enabled(r) === (state === 1))) &&
                [r.code, r.en, r.ru, r.group].join(" ").toLowerCase().includes(q.toLowerCase()),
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
    const preview = useEvent(async () => {
        try {
            const diff = await api<Diff>("preview_catalog", { tool, text });
            show({ source: text, diff });
            fail("");
        } catch (e) {
            fail(String(e));
            show(undefined);
        }
    });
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
                show(undefined);
                move(0);
                select("");
                setTopic(0);
            } catch (e) {
                fail(String(e));
            }
        };
    }
    function batch(on: boolean) {
        return () => {
            const keys = new Set(
                filtered
                    .filter(
                        (r) =>
                            (tool !== "ruff" || !r.preview || p.preview) &&
                            !parent?.ignore.includes(r.code),
                    )
                    .map((r) => r.code),
            );
            const rules = p.rules.filter((x) => !keys.has(x));
            const ignore = p.ignore.filter((x) => !keys.has(x));
            if (on) {
                rules.push(...keys);
            } else {
                ignore.push(...keys);
            }
            change({ rules, ignore });
            move(0);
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
                    <div className="catalog-search">
                        <Input
                            aria-label={t("Search rules", "Поиск правил")}
                            value={q}
                            placeholder={t("Search rules", "Поиск правил")}
                            onChange={updateSearch}
                        />
                        <div className="catalog-filters">
                            <div className="field">
                                <small>{t("Topic", "Тема")}</small>
                                <Pick
                                    label={t("Topic", "Тема")}
                                    items={names}
                                    value={names[topic]}
                                    set={chooseTopic}
                                />
                            </div>
                            <div className="field">
                                <small>{t("Selection", "Отбор")}</small>
                                <Pick
                                    label={filters[0]}
                                    items={filters}
                                    value={filters[state]}
                                    set={filterState}
                                />
                            </div>
                            <div className="field">
                                <small>
                                    {tool === "ty"
                                        ? t("Default severity", "Уровень по умолчанию")
                                        : t("Tool group", "Группа инструмента")}
                                </small>
                                <Pick label={all} items={groups} value={group || all} set={pick} />
                            </div>
                        </div>
                    </div>
                    {(!!group || !!topic) && filtered.length > 0 && !p.project_mode && (
                        <div className="line">
                            <Button variant="outline" onClick={batch(true)}>
                                {t("Select filtered rules", "Выбрать отфильтрованные правила")}
                            </Button>
                            <Button variant="outline" onClick={batch(false)}>
                                {t("Ignore filtered rules", "Исключить отфильтрованные правила")}
                            </Button>
                        </div>
                    )}
                    {!filtered.length && (
                        <small className="empty">
                            {t("No matching rules", "Нет подходящих правил")}
                        </small>
                    )}
                    {filtered.slice(page * 30, page * 30 + 30).map((r) => (
                        <Row
                            key={r.code}
                            title={r.code + " · " + r.group + (r.preview ? " · " + filters[3] : "")}
                            hint={t(r.en, r.ru ?? r.en)}
                        >
                            <details className="rule-info">
                                <summary
                                    aria-label={t("Official description", "Официальное описание")}
                                >
                                    <Info />
                                </summary>
                                <div>
                                    <small>{r.en}</small>
                                    <code>{r.url}</code>
                                </div>
                            </details>
                            <Switch
                                aria-label={r.code}
                                checked={enabled(r)}
                                disabled={
                                    p.project_mode ||
                                    (tool === "ruff" && r.preview && !p.preview) ||
                                    parent?.ignore.includes(r.code)
                                }
                                onCheckedChange={toggle(r)}
                            />
                        </Row>
                    ))}
                    <div className="line">
                        <Button
                            variant="outline"
                            aria-label={t("Previous rule page", "Предыдущая страница правил")}
                            disabled={!page}
                            onClick={back}
                        >
                            ←
                        </Button>
                        {page + 1}
                        <Button
                            variant="outline"
                            disabled={(page + 1) * 30 >= filtered.length}
                            aria-label={t("Next rule page", "Следующая страница правил")}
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
                                "Paste signed catalog or locale JSON",
                                "Вставьте подписанный JSON каталога или перевода",
                            )}
                        />
                        <div className="line">
                            <Button disabled={!text} onClick={preview}>
                                {t("Review changes", "Проверить изменения")}
                            </Button>
                            <ConfirmAction
                                t={t}
                                label={t("Roll back", "Откатить")}
                                message={t(
                                    "Restore the previous catalog?",
                                    "Восстановить предыдущий каталог?",
                                )}
                                action={install(true)}
                            />
                        </div>
                        {review && text === review.source && (
                            <>
                                <h3>
                                    {review.diff.from} → {review.diff.to} · {review.diff.upstream}
                                </h3>
                                {(["added", "changed", "removed"] as const).map((key, i) => (
                                    <details key={key}>
                                        <summary>
                                            {
                                                [
                                                    t("Added", "Добавлены"),
                                                    t("Changed", "Изменены"),
                                                    t("Removed", "Удалены"),
                                                ][i]
                                            }{" "}
                                            · {review.diff[key].length}
                                        </summary>
                                        <pre>{review.diff[key].join(", ")}</pre>
                                    </details>
                                ))}
                                <small>
                                    {t(
                                        "Signature verified with local publisher key",
                                        "Подпись проверена локальным ключом издателя",
                                    )}{" "}
                                    {review.diff.issuer} · {review.diff.locale}
                                </small>
                                <Button onClick={install(false)}>{t("Apply", "Применить")}</Button>
                            </>
                        )}
                    </details>
                </>
            )}
        </>
    );
}
