/**
 * The address to follow, or `null` if it leaves this origin (FR-003). The
 * engine only hands over its own paths: anything else is not followed.
 */
export function sameOrigin(location: unknown, origin: string): string | null {
	if (typeof location !== "string" || location === "") return null;
	try {
		const url = new URL(location, origin);
		return url.origin === origin ? url.href : null;
	} catch {
		return null;
	}
}
