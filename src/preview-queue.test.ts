import { expect, test } from "bun:test";

import { previewQueue } from "./preview-queue";
test("preview drops superseded and unmounted work and recovers after failure", async () => {
    const schedule = previewQueue();
    const seen: number[] = [];
    const run = (id: number, active = true) =>
        schedule(
            async () => {
                seen.push(id);
                if (id === 1) {
                    throw new Error("offline");
                }
                return id;
            },
            () => active,
        );
    const first = run(1).catch(() => 0);
    await Promise.resolve();
    const stale = run(2);
    const fresh = run(3);
    expect(await Promise.all([first, stale, fresh])).toEqual([0, undefined, 3]);
    expect(await run(4, false)).toBeUndefined();
    expect(seen).toEqual([1, 3]);
});
