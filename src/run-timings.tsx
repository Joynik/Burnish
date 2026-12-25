import * as React from "react";

import type { Timings, Translate } from "./model";

export function RunTimings({ data, t }: { data: Timings; t: Translate }) {
    const duration = (ms: number) =>
        ms < 1000 ? ms + t(" ms", " мс") : (ms / 1000).toFixed(2) + t(" s", " с");
    const rows = [
        { tool: t("Setup", "Подготовка"), elapsed_ms: data.setup_ms },
        { tool: t("Queue", "Ожидание"), elapsed_ms: data.queue_ms },
        ...(data.doctor_ms === null ? [] : [{ tool: "Doctor", elapsed_ms: data.doctor_ms }]),
        ...data.steps,
    ];
    return (
        <details className="timings">
            <summary>
                {t("Check duration", "Время проверки")} · {duration(data.total_ms)}
            </summary>
            {rows.map((row, i) => (
                <div className="timing-line" key={row.tool + "-" + String(i)}>
                    <span>{row.tool}</span>
                    <progress
                        value={row.elapsed_ms}
                        max={Math.max(data.total_ms, 1)}
                        aria-label={row.tool}
                    />
                    <span>{duration(row.elapsed_ms)}</span>
                    {"cache_directory" in row && (
                        <small title={String(row.cache_directory)}>
                            {"cache_nonempty" in row && row.cache_nonempty
                                ? t("Existing cache data", "В кеше были данные")
                                : t("Empty cache", "Пустой кеш")}
                        </small>
                    )}
                </div>
            ))}
            <small>
                {t(
                    "Cache contents are measured before launch. Cache hits are unknown.",
                    "Содержимое кеша проверяется до запуска. Число обращений к нему неизвестно.",
                )}
            </small>
        </details>
    );
}
