import * as React from "react";
import type { ReactNode } from "react";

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
    set,
}: {
    label: string;
    value: string;
    items: string[];
    set: (v: string) => void;
}) {
    return (
        <Select value={value} onValueChange={set}>
            <SelectTrigger aria-label={label}>
                <SelectValue placeholder={label} />
            </SelectTrigger>
            <SelectContent position="popper" sideOffset={5}>
                <SelectGroup>
                    {items.map((x) => (
                        <SelectItem key={x} value={x}>
                            {x}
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
