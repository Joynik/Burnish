export const colors = [
    ["#285cc9", "#90b6ff"],
    ["#bd3442", "#ff939d"],
    ["#087354", "#62d9ad"],
    ["#b4490d", "#ffad71"],
];
export function accent(index: number, dark: boolean) {
    return (colors[index] ?? colors[0])[Number(dark)];
}
