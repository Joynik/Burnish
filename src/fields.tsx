import { CircleHelp } from "lucide-react";
import { AlertDialog, Tooltip } from "radix-ui";
import * as React from "react";
import type { ReactNode } from "react";

import { Button } from "./components/ui/button";
import {
    Select,
    SelectContent,
    SelectGroup,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "./components/ui/select";
import { Tabs, TabsList, TabsTrigger } from "./components/ui/tabs";
export function Pick({
    label,
    value,
    items,
    labels,
    set,
}: {
    label: string;
    value: string;
    items: string[];
    labels?: Record<string, string>;
    set: (v: string) => void;
}) {
    return (
        <Select value={value} onValueChange={set}>
            <SelectTrigger aria-label={label} title={label}>
                <SelectValue placeholder={label} />
            </SelectTrigger>
            <SelectContent position="popper" sideOffset={5}>
                <SelectGroup>
                    {items.map((x) => (
                        <SelectItem key={x} value={x}>
                            {labels?.[x] ?? x}
                        </SelectItem>
                    ))}
                </SelectGroup>
            </SelectContent>
        </Select>
    );
}
export function Row({
    title,
    hint,
    children,
}: {
    title: ReactNode;
    hint?: string;
    children?: ReactNode;
}) {
    return (
        <section className="row">
            <div>
                <b>{title}</b>
                {hint && <small>{hint}</small>}
            </div>
            {children}
        </section>
    );
}
export function Seg({
    items,
    value,
    set,
}: {
    items: string[];
    value: number;
    set: (n: number) => void;
}) {
    const changeTab = React.useCallback(
        (v: string) => {
            return set(+v);
        },
        [set],
    );
    return (
        <Tabs value={String(value)} onValueChange={changeTab}>
            <TabsList>
                {items.map((x, j) => (
                    <TabsTrigger key={x} value={String(j)}>
                        {x}
                    </TabsTrigger>
                ))}
            </TabsList>
        </Tabs>
    );
}

export function ConfirmAction({
    icon,
    label,
    message,
    t,
    action,
}: {
    icon?: ReactNode;
    label: string;
    message: string;
    t: import("./model").Translate;
    action: () => void;
}) {
    const [container, setContainer] = React.useState<HTMLDialogElement | null>(null);
    const mount = React.useCallback((node: HTMLButtonElement | null) => {
        if (node) {
            setContainer(node.closest("dialog"));
        }
    }, []);
    return (
        <AlertDialog.Root>
            <AlertDialog.Trigger asChild>
                <Button ref={mount} variant="outline" aria-label={label} title={label}>
                    {icon ?? label}
                </Button>
            </AlertDialog.Trigger>
            <AlertDialog.Portal container={container}>
                <AlertDialog.Overlay className="shade" />
                <AlertDialog.Content className="confirm">
                    <AlertDialog.Title>{label}</AlertDialog.Title>
                    <AlertDialog.Description>{message}</AlertDialog.Description>
                    <div className="line">
                        <AlertDialog.Cancel asChild>
                            <Button variant="outline">{t("Cancel", "Отмена")}</Button>
                        </AlertDialog.Cancel>
                        <AlertDialog.Action asChild>
                            <Button onClick={action}>{t("Confirm", "Подтвердить")}</Button>
                        </AlertDialog.Action>
                    </div>
                </AlertDialog.Content>
            </AlertDialog.Portal>
        </AlertDialog.Root>
    );
}

export function Help({ text }: { text: string }) {
    return (
        <Tooltip.Provider delayDuration={250}>
            <Tooltip.Root>
                <Tooltip.Trigger className="help" aria-label={text}>
                    <CircleHelp />
                </Tooltip.Trigger>
                <Tooltip.Portal>
                    <Tooltip.Content className="tip" collisionPadding={12} sideOffset={7}>
                        {text}
                    </Tooltip.Content>
                </Tooltip.Portal>
            </Tooltip.Root>
        </Tooltip.Provider>
    );
}

export function Selection({
    title,
    hint,
    children,
}: {
    title: string;
    hint: string;
    children: ReactNode;
}) {
    return (
        <section className="selection">
            <div>
                <b>{title}</b>
                <small>{hint}</small>
            </div>
            {children}
        </section>
    );
}
