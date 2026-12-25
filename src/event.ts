import { useCallback, useLayoutEffect, useRef } from "react";
// A stable event handler always sees the most recently committed form values.
export function useEvent<A extends unknown[], R>(handler: (...args: A) => R) {
    const latest = useRef(handler);
    useLayoutEffect(() => {
        latest.current = handler;
    }, [handler]);
    return useCallback((...args: A) => latest.current(...args), []);
}
