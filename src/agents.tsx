import * as React from "react";
import { useEffect, useState } from "react";

import { Button } from "./components/ui/button";
import { Pick, Row, Selection } from "./fields";
import { label } from "./labels";
import { api, type Settings, type Translate } from "./model";
export function Jobs({ t }: { t: Translate }) {
    const [jobs, set] = useState<[number, string, string, string][]>([]),
        [error, fail] = useState("");
    useEffect(() => {
        let alive = true;
        async function refresh() {
            try {
                const rows = await api<typeof jobs>("jobs");
                if (alive) {
                    set(rows);
                    fail("");
                }
            } catch (e) {
                if (alive) {
                    fail(String(e));
                }
            }
        }
        void refresh();
        const id = setInterval(refresh, 1300);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, []);
    function cancel(id: number) {
        return () => api("cancel", id).catch((e) => fail(String(e)));
    }
    return (
        <>
            {error && <pre>{error}</pre>}
            {jobs.map(([id, p, source, step]) => (
                <Row
                    title={"#" + id + " · " + label(source, t) + " · " + label(step, t)}
                    key={id}
                    hint={p}
                >
                    <Button variant="outline" onClick={cancel(id)}>
                        {t("Cancel", "Отменить")}
                    </Button>
                </Row>
            ))}
        </>
    );
}
export function Agents({ s, t }: { s: Settings; t: Translate }) {
    const [scope, choose] = useState(""),
        [status, show] = useState("");
    const global = t("All projects", "Все проекты");
    const items = React.useMemo(() => [global, ...Object.keys(s.projects)], [global, s.projects]);
    function action(kind: string, install: boolean) {
        return async () => {
            try {
                show(
                    await api<string>("link", {
                        project: kind === "cli" || !scope || scope === global ? null : scope,
                        kind,
                        install,
                    }),
                );
            } catch (e) {
                show(String(e));
            }
        };
    }
    return (
        <>
            <Selection
                title={t("Skill installation", "Установка Skill")}
                hint={t(
                    "Choose where agents can use the Skill. The CLI link is always global.",
                    "Выберите, где агентам доступен Skill. Ссылка на CLI всегда общая.",
                )}
            >
                <Pick
                    label={t("Scope", "Область")}
                    value={scope || global}
                    items={items}
                    set={choose}
                />
            </Selection>
            {["cli", "agents", "claude"].map((kind, i) => (
                <Row
                    key={kind}
                    title={["CLI", "Codex · Pi · OpenCode", "Claude Code"][i]}
                    hint={
                        [
                            "~/.local/bin/burnish",
                            (scope && scope !== global ? scope : "~") + "/.agents/skills/burnish",
                            (scope && scope !== global ? scope : "~") + "/.claude/skills/burnish",
                        ][i]
                    }
                >
                    <span>
                        <Button variant="outline" onClick={action(kind, true)}>
                            {t("Link", "Создать ссылку")}
                        </Button>
                        <Button variant="outline" onClick={action(kind, false)}>
                            {t("Unlink", "Убрать ссылку")}
                        </Button>
                    </span>
                </Row>
            ))}
            {status && <pre>{status}</pre>}
        </>
    );
}
