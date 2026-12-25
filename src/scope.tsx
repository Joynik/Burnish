import { Check, ChevronDown, ListFilter } from "lucide-react";
import { DropdownMenu as Menu } from "radix-ui";
import * as React from "react";

import { Button } from "./components/ui/button";
import { useEvent } from "./event";
import type { Translate } from "./model";

const names: Record<string, string> = {
    python: "Python",
    rust: "Rust",
    javascript: "JavaScript",
    typescript: "TypeScript",
    markdown: "Markdown",
    toml: "TOML",
    shell: "Shell",
};
const display = (id: string) => names[id] ?? id;
function keepOpen(event: Event) {
    event.preventDefault();
}

export function LanguageScope({
    value,
    set,
    detected,
    t,
    explicit,
}: {
    value: string[];
    set: (list: string[]) => void;
    detected: string[];
    t: Translate;
    explicit: boolean;
}) {
    const all = t("All languages", "Все языки");
    const items = [...new Set([...detected, "python", "rust", "javascript", "typescript"])];
    function toggle(id: string) {
        return () =>
            set(
                value.includes(id)
                    ? value.filter((x) => x !== id)
                    : items.filter((x) => x === id || value.includes(x)),
            );
    }
    const reset = useEvent(() => set([]));
    const selected = value.map(display).join(", ");
    return (
        <Menu.Root>
            <Menu.Trigger asChild>
                <Button
                    variant="outline"
                    disabled={explicit}
                    title={
                        explicit
                            ? t(
                                  "The explicit profile sets the tools",
                                  "Инструменты определяет выбранный профиль",
                              )
                            : selected || all
                    }
                >
                    <ListFilter />
                    {explicit
                        ? t("By profile", "По профилю")
                        : value.length > 2
                          ? t("Languages", "Языки") + " · " + value.length
                          : selected || all}
                    <ChevronDown />
                </Button>
            </Menu.Trigger>
            <Menu.Portal>
                <Menu.Content
                    className="scope-menu"
                    align="start"
                    sideOffset={6}
                    collisionPadding={12}
                >
                    <Menu.CheckboxItem
                        checked={!value.length}
                        onCheckedChange={reset}
                        onSelect={keepOpen}
                    >
                        <Menu.ItemIndicator>
                            <Check />
                        </Menu.ItemIndicator>
                        {all}
                    </Menu.CheckboxItem>
                    {items.map((item, i) => (
                        <Menu.Group key={item}>
                            {i === 0 && detected.length > 0 && (
                                <Menu.Label>{t("Project languages", "Языки проекта")}</Menu.Label>
                            )}
                            {i === new Set(detected).size && (
                                <Menu.Label>{t("Other languages", "Другие языки")}</Menu.Label>
                            )}
                            <Menu.CheckboxItem
                                checked={value.includes(item)}
                                onCheckedChange={toggle(item)}
                                onSelect={keepOpen}
                            >
                                <Menu.ItemIndicator>
                                    <Check />
                                </Menu.ItemIndicator>
                                {display(item)}
                            </Menu.CheckboxItem>
                        </Menu.Group>
                    ))}
                    <Menu.Item className="apply-scope">{t("Done", "Готово")}</Menu.Item>
                </Menu.Content>
            </Menu.Portal>
        </Menu.Root>
    );
}
