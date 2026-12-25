import * as React from "react";
import { useEffect, useState } from "react";

import { Button } from "./components/ui/button";
import type { Policy } from "./contracts";
import { useEvent } from "./event";
import { api, type Translate } from "./model";
import { previewQueue } from "./preview-queue";

const schedule = previewQueue();
type Rendered = { stdout: string; stderr: string; code: number; remaining: number };
type Props = {
    id: number;
    json: boolean;
    policy?: Policy;
    tool: string;
    search: string;
    severity: string;
    t: Translate;
};
const limit = 50;
export function AgentPreview({ id, json, tool, search, severity, policy, t }: Props) {
    const [offset, set] = useState(0);
    const [result, show] = useState<Rendered>();
    const [error, fail] = useState("");
    const move = (delta: number) => {
        show(undefined);
        fail("");
        set((n) => Math.max(0, n + delta));
    };
    const previous = useEvent(() => move(-limit));
    const next = useEvent(() => move(limit));
    useEffect(() => {
        let active = true;
        const options = {
            ...policy,
            format: json ? "json" : "agent",
            offset,
            limit,
            tool: tool || null,
            search: search || null,
            severity: severity || null,
        };
        schedule(
            () => api<Rendered>("render", { id, options }),
            () => active,
        )
            .then((data) => {
                if (active) {
                    show(data);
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
    }, [id, json, tool, search, severity, offset, policy]);
    if (error) {
        return (
            <>
                <pre role="alert">{error}</pre>
                {offset > 0 && (
                    <Button variant="outline" onClick={previous}>
                        {t("Previous", "Назад")}
                    </Button>
                )}
            </>
        );
    }
    if (!result) {
        return <small>{t("Loading results…", "Загрузка результатов…")}</small>;
    }
    return (
        <>
            <div className="line">
                <small>
                    {t("Exit code", "Код завершения")} · {result.code}
                </small>
                {(offset > 0 || result.remaining > 0) && (
                    <>
                        <Button variant="outline" onClick={previous} disabled={!offset}>
                            {t("Previous", "Назад")}
                        </Button>
                        <small>
                            {t("Page", "Страница")} {1 + offset / limit}
                        </small>
                        <Button variant="outline" onClick={next} disabled={!result.remaining}>
                            {t("Next", "Далее")}
                        </Button>
                    </>
                )}
            </div>
            <pre>{result.stdout}</pre>
            {result.stderr && <pre>{result.stderr}</pre>}
        </>
    );
}
