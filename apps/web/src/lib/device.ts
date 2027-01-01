export const DEVICES = ["mobile", "tablet", "desktop"] as const;
export type Device = (typeof DEVICES)[number];

/**
 * Picks a composition from the user agent (WEB-ADR-014). It never decides
 * capabilities: touch, pointer and motion are media queries. Unknown → mobile.
 */
export function detectDevice(userAgent: string | null): Device {
	const ua = userAgent ?? "";
	if (/iPad|Tablet|Silk|PlayBook/i.test(ua) || (/Android/i.test(ua) && !/Mobile/i.test(ua))) return "tablet";
	if (/Mobi|iPhone|iPod|Android/i.test(ua)) return "mobile";
	if (/Windows NT|Macintosh|X11|CrOS/i.test(ua)) return "desktop";
	return "mobile";
}

/** Breakpoints of DESIGN.md: below 640 phone, 640 to 1023 tablet, 1024 and wider desktop. */
export const DEVICE_QUERIES = { mobile: "(width < 640px)", desktop: "(width >= 1024px)" } as const;
/** The brand intro is for tablet and desktop only (WEB-ADR-017). */
export const INTRO_QUERY = "(width >= 640px)";
