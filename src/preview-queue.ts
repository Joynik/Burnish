// Only the newest pending preview needs an IPC round trip.
export function previewQueue() {
    let tail = Promise.resolve();
    let latest = 0;
    return function schedule<T>(request: () => Promise<T>, active: () => boolean) {
        const ticket = ++latest;
        const result = tail.then(() => (ticket === latest && active() ? request() : undefined));
        tail = result.then(
            () => undefined,
            () => undefined,
        );
        return result;
    };
}
