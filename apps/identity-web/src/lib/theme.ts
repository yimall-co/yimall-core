import { useSyncExternalStore } from "react";

export const THEMES = ["system", "light", "dark"] as const;
export type Theme = (typeof THEMES)[number];

/** Also read by `public/theme.js`, before the first paint. The only thing the interface keeps in the browser. */
const KEY = "yimall-theme";
const listeners = new Set<() => void>();
const root = document.documentElement;

const current = (): Theme => THEMES.find((theme) => theme === root.dataset.theme) ?? "system";

/** `system` leaves no mark: the styles follow the preference of the system. */
function apply(theme: string | null) {
	if (theme === "light" || theme === "dark") root.dataset.theme = theme;
	else delete root.dataset.theme;
	for (const listener of listeners) listener();
}

export function setTheme(theme: Theme) {
	apply(theme);
	try {
		if (theme === "system") localStorage.removeItem(KEY);
		else localStorage.setItem(KEY, theme);
	} catch {
		// Without storage it lasts as long as the page.
	}
}

// Chosen in another tab.
window.addEventListener("storage", ({ key, newValue }) => key === KEY && apply(newValue));

export const useTheme = () =>
	useSyncExternalStore((listener) => {
		listeners.add(listener);
		return () => listeners.delete(listener);
	}, current);
