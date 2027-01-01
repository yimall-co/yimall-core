const isObject = (value: unknown): value is Record<string, unknown> =>
	typeof value === "object" && value !== null && !Array.isArray(value);

/** Remote texts win; anything absent, or of another shape, keeps the local value. */
export function mergeMessages<T>(local: T, remote: unknown): T {
	if (isObject(local)) {
		const source = isObject(remote) ? remote : {};
		return Object.fromEntries(Object.entries(local).map(([key, value]) => [key, mergeMessages(value, source[key])])) as T;
	}
	if (Array.isArray(local)) return (Array.isArray(remote) && remote.length === local.length ? remote : local) as T;
	return (typeof remote === typeof local && remote !== "" ? remote : local) as T;
}
