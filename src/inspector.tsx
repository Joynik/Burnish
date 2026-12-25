import * as React from "react";
import { useState } from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { useEvent } from "./event";
import { ConfirmAction, Pick } from "./fields";
import { label } from "./labels";
import { api, type Finding, type Translate } from "./model";

type Detail = {
    summary: string;
    context: [number, string][] | null;
    profile: string;
    profile_source: string;
    definition_source: string;
    version: string;
    preset: string;
    selectors: [string, string[]][];
    compared_to: number | null;
    rule: { description: string; url: string } | null;
    example: string | null;
    severity_source: string;
};
const editors = ["VS Code", "Cursor", "Zed", "IntelliJ IDEA"];
const names = ["code", "cursor", "zed", "idea", "custom"];
export function Inspector({
    id,
    r,
    t,
}: {
    id: number;
    r: Finding & { number: number };
    t: Translate;
}) {
    const [data, show] = useState<Detail>();
    const [status, notify] = useState("");
    const [editor, choose] = useState(() => localStorage.getItem("editor") ?? "code");
    const [program, path] = useState(() => localStorage.getItem("editorPath") ?? "");
    const [args, edit] = useState(
        () => localStorage.getItem("editorArgs") ?? '["{file}:{line}:{column}"]',
    );
    const items = React.useMemo(() => [...editors, t("Custom command", "Своя команда")], [t]);
    const select = useEvent((v: string) => choose(names[items.indexOf(v)]));
    const editPath = useEvent((e: React.ChangeEvent<HTMLInputElement>) => path(e.target.value));
    const editArgs = useEvent((e: React.ChangeEvent<HTMLInputElement>) => edit(e.target.value));
    const number = r.number;
    React.useEffect(() => {
        let active = true;
        api<Detail>("inspection", { id, number })
            .then((d) => {
                if (active) {
                    show(d);
                }
                return d;
            })
            .catch((e) => {
                if (active) {
                    notify(String(e));
                }
            });
        return () => {
            active = false;
        };
    }, [id, number]);
    const copy = useEvent(async () => {
        try {
            await navigator.clipboard.writeText(data?.summary ?? r.message);
            notify(t("Copied", "Скопировано"));
        } catch (e) {
            notify(String(e));
        }
    });
    const open = useEvent(async () => {
        try {
            const custom = editor === "custom";
            await api("open_editor", {
                id,
                number,
                editor: {
                    name: editor,
                    program: custom ? program : "",
                    args: custom ? JSON.parse(args) : [],
                },
            });
            localStorage.setItem("editor", editor);
            if (custom) {
                localStorage.setItem("editorPath", program);
                localStorage.setItem("editorArgs", args);
            }
            notify("");
        } catch (e) {
            notify(String(e));
        }
    });
    const title = t("Open in editor", "Открыть в редакторе");
    return (
        <div className="inspector">
            {data && (
                <>
                    <small>
                        {data.version} · {data.profile} ({label(data.profile_source, t)}
                        {data.profile_source !== data.definition_source &&
                            " / " + label(data.definition_source, t)}
                        ) → {data.preset} · {label(r.severity, t)} ({data.severity_source})
                    </small>
                    {r.change && (
                        <small>
                            {label(r.change, t)} · #{data.compared_to}
                        </small>
                    )}
                    {data.selectors.map(([key, from]) => (
                        <small key={key}>
                            {key} · {from.join(", ")}
                        </small>
                    ))}
                    {data.rule && <p>{data.rule.description}</p>}
                    {data.example && <small>{data.example}</small>}
                    {data.context ? (
                        <pre>
                            {data.context.map(([n, line]) =>
                                n === r.line ? (
                                    <mark key={n}>
                                        {n} {line}
                                    </mark>
                                ) : (
                                    <span key={n}>
                                        {n} {line}
                                    </span>
                                ),
                            )}
                        </pre>
                    ) : (
                        <small>
                            {t(
                                "Source changed or unavailable. Run the check again.",
                                "Файл изменился или недоступен. Повторите проверку.",
                            )}
                        </small>
                    )}
                    {data.context && (
                        <>
                            <Pick
                                label={t("Editor", "Редактор")}
                                items={items}
                                value={items[names.indexOf(editor)]}
                                set={select}
                            />
                            {editor === "custom" ? (
                                <>
                                    <Input
                                        aria-label={t(
                                            "Absolute executable path",
                                            "Абсолютный путь к программе",
                                        )}
                                        placeholder="/usr/local/bin/editor"
                                        value={program}
                                        onChange={editPath}
                                    />
                                    <Input
                                        aria-label={t(
                                            "Arguments as JSON",
                                            "Аргументы в формате JSON",
                                        )}
                                        value={args}
                                        onChange={editArgs}
                                    />
                                    <small>
                                        {t(
                                            "Review executable and arguments before launching.",
                                            "Проверьте программу и аргументы перед запуском.",
                                        )}{" "}
                                        {"{file} {line} {column}"}
                                    </small>
                                    <ConfirmAction
                                        label={title}
                                        message={program + " " + args}
                                        action={open}
                                        t={t}
                                    />
                                </>
                            ) : (
                                <Button variant="outline" onClick={open}>
                                    {title}
                                </Button>
                            )}
                        </>
                    )}
                </>
            )}
            <Button variant="outline" onClick={copy}>
                {t("Copy diagnostic", "Скопировать замечание")}
            </Button>
            {status && <output>{status}</output>}
        </div>
    );
}
