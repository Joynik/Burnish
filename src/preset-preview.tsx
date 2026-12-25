import * as React from "react";

import { Button } from "./components/ui/button";
import type { Summary } from "./contracts";
import { useEvent } from "./event";
import { Pick } from "./fields";
import { label } from "./labels";
import { api, type Preset, type Translate } from "./model";

type Impact = {
    profiles: string[];
    projects: string[];
    added?: string[];
    removed?: string[];
    missing?: string[];
    before?: number;
    after?: number;
    quality?: Summary;
    sample?: [string, string][];
};
export function PresetPreview({
    projects,
    name,
    candidate,
    apply,
    discard,
    t,
}: {
    projects: string[];
    name: string;
    candidate: Preset;
    apply: () => void;
    discard: () => void;
    t: Translate;
}) {
    const [target, select] = React.useState(projects[0] ?? "");
    const [result, show] = React.useState<{ data?: Impact; error?: string; key: string }>();
    const [busy, pending] = React.useState(false);
    const key = JSON.stringify({ project: target || null, name, candidate });
    const generation = React.useRef(0);
    const preview = useEvent(async (execute: boolean) => {
        const ticket = ++generation.current;
        pending(true);
        try {
            const data = await api<Impact>("preview_preset", { ...JSON.parse(key), execute });
            if (ticket === generation.current) {
                show({ data, key });
            }
        } catch (e) {
            if (ticket === generation.current) {
                show({ error: String(e), key });
            }
        } finally {
            if (ticket === generation.current) {
                pending(false);
            }
        }
    });
    const inspect = useEvent(() => preview(false));
    const compare = useEvent(() => preview(true));
    const data = result?.key === key ? result.data : undefined;
    return (
        <div className="preset-preview">
            <strong>
                {t("Unsaved draft", "Несохранённый черновик")} · {name}
            </strong>
            <div className="line">
                <Button variant="outline" disabled={busy} onClick={inspect}>
                    {t("Preview impact", "Показать влияние")}
                </Button>
                {!!projects.length && (
                    <>
                        <Pick
                            label={t("Test project", "Тестовый проект")}
                            value={target}
                            items={projects}
                            set={select}
                        />
                        <Button variant="outline" disabled={busy} onClick={compare}>
                            {t("Run both versions", "Проверить обе версии")}
                        </Button>
                    </>
                )}
            </div>
            <small>
                {t(
                    "Trial runs use temporary caches and leave history unchanged.",
                    "Пробные запуски используют временный кеш и не попадают в историю.",
                )}
            </small>
            {busy && <div className="progress" />}
            {result?.key === key && result.error && <pre>{result.error}</pre>}
            {data && (
                <>
                    <small>
                        {t("Affected profiles", "Затронутые профили")} ·{" "}
                        {data.profiles.join(", ") || "—"}
                    </small>
                    <small>
                        {t("Projects with matching bindings", "Проекты с подходящими привязками")} ·{" "}
                        {data.projects.join(", ") || "—"}
                    </small>
                    {data.added && data.removed && (
                        <pre>
                            {t("Catalog estimates", "Оценка по каталогу")}
                            {"\n+"}
                            {data.added.length} · {data.added.join(", ")}
                            {"\n−"}
                            {data.removed.length} · {data.removed.join(", ")}
                        </pre>
                    )}
                    {!!data.missing?.length && (
                        <small>
                            {t("Unknown selectors", "Неизвестные селекторы")} ·{" "}
                            {data.missing.join(", ")}
                        </small>
                    )}
                    {data.quality && (
                        <>
                            <strong>
                                {t("Active findings", "Активные замечания")} · {data.before} →{" "}
                                {data.after}
                            </strong>
                            <small>
                                {t("New errors", "Новые ошибки")} {data.quality.new_errors} ·{" "}
                                {t("New warnings", "Новые предупреждения")}{" "}
                                {data.quality.new_warnings} · {t("Resolved", "Устранены")}{" "}
                                {data.quality.resolved} · {t("Ambiguous", "Неоднозначные")}{" "}
                                {data.quality.ambiguous}
                            </small>
                            {!!data.sample?.length && (
                                <pre>
                                    {data.sample
                                        .map(([k, line]) => label(k, t) + " · " + line)
                                        .join("\n")}
                                </pre>
                            )}
                        </>
                    )}
                </>
            )}
            <div className="line">
                <Button disabled={busy} onClick={apply}>
                    {t("Save preset", "Сохранить пресет")}
                </Button>
                <Button variant="ghost" onClick={discard}>
                    {t("Discard draft", "Отменить изменения")}
                </Button>
            </div>
        </div>
    );
}
