"use client";

import { getPreference } from "shared/hooks/use-preference";

/** A slow network must not keep the old page frozen on screen. */
const TIMEOUT_MS = 1500;
let settle: (() => void) | undefined;

/** Called once the page is rendered in the new language. */
export const languageRendered = () => settle?.();

/** A change that happens at once (theme): the same unveil, with nothing to wait for. */
export function unveil(update: () => void) {
	if (!document.startViewTransition || !getPreference("motion")) return update();
	const transition = document.startViewTransition(update);
	void transition.ready.catch(() => {});
	void transition.finished.catch(() => {});
}

/**
 * Holds the current page on screen while the other language renders, then
 * unveils it (globals.css). Without the API, or with animations off, it simply
 * changes.
 */
export function withTransition(navigate: () => void) {
	if (!document.startViewTransition || !getPreference("motion")) return navigate();

	const transition = document.startViewTransition(
		() =>
			new Promise<void>((resolve) => {
				const timer = setTimeout(resolve, TIMEOUT_MS);
				settle = () => {
					settle = undefined;
					clearTimeout(timer);
					resolve();
				};
				navigate();
			}),
	);
	// A skipped transition (hidden tab, second click) rejects; the page still changes.
	void transition.ready.catch(() => {});
	void transition.finished.catch(() => {});
}
