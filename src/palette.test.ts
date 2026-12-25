import { expect, test } from "bun:test";

import { accent, colors } from "./palette";

function luminance(hex: string) {
    const [r, g, b] = [1, 3, 5].map((start) => {
        const channel = parseInt(hex.slice(start, start + 2), 16) / 255;
        return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

test("every accent keeps small text legible on both surfaces and primary buttons", async () => {
    const css = await Bun.file(import.meta.dir + "/workspace.css").text();
    for (const dark of [false, true]) {
        const block = css.split(dark ? ":root.dark {" : ":root:not(.dark) {")[1].split("}")[0];
        for (const key of ["background", "canvas", "primary-foreground"]) {
            const value = block.split("--" + key + ": ")[1].split(";")[0];
            const surface = luminance(["white", "#fff"].includes(value) ? "#ffffff" : value);
            colors.forEach((_, i) => {
                const color = luminance(accent(i, dark));
                expect(
                    (Math.max(surface, color) + 0.05) / (Math.min(surface, color) + 0.05),
                ).toBeGreaterThanOrEqual(4.5);
            });
        }
    }
});
test("unknown accent from saved settings falls back to blue", () => {
    expect(accent(-1, false)).toBe(colors[0][0]);
    expect(accent(colors.length, true)).toBe(colors[0][1]);
});
