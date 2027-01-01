"use client";

import { useSyncExternalStore } from "react";

/** Only preferences and "intro seen" are ever stored in the browser (WEB-ADR-011). */
export type Preference = "motion" | "sound";
const KEY = { motion: "yimall-motion", sound: "yimall-sound" } as const;

const read = (key: string) => {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
};
export const storeValue = (key: string, value: string) => {
	try {
		localStorage.setItem(key, value);
	} catch {
		// Private mode: the choice lasts for this page only.
	}
};

const memory: Partial<Record<Preference, boolean>> = {};
const listeners = new Set<() => void>();

export function getPreference(name: Preference): boolean {
	const stored = memory[name] ?? (read(KEY[name]) ? read(KEY[name]) === "on" : undefined);
	if (stored !== undefined) return stored;
	// The system setting decides motion until the person picks (BR-011). Sound is opt-in (FR-060).
	return name === "motion" ? !matchMedia("(prefers-reduced-motion: reduce)").matches : false;
}

export function setPreference(name: Preference, value: boolean) {
	memory[name] = value;
	storeValue(KEY[name], value ? "on" : "off");
	if (name === "motion") document.documentElement.classList.toggle("still", !value);
	listeners.forEach((notify) => notify());
}

export function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}

export const usePreference = (name: Preference) =>
	useSyncExternalStore(
		subscribe,
		() => getPreference(name),
		() => name === "motion",
	);

export const THEMES = ["system", "light", "dark"] as const;
export type Theme = (typeof THEMES)[number];
const THEME_KEY = "yimall-theme";
let chosenTheme: Theme | undefined;

export function getTheme(): Theme {
	const stored = chosenTheme ?? read(THEME_KEY);
	return stored === "light" || stored === "dark" ? stored : "system";
}

/** The classes CSS reads. With "system" there is none and the media query decides. */
export function applyTheme() {
	const theme = getTheme();
	document.documentElement.classList.toggle("light", theme === "light");
	document.documentElement.classList.toggle("dark", theme === "dark");
}

export function setTheme(theme: Theme) {
	chosenTheme = theme;
	storeValue(THEME_KEY, theme);
	applyTheme();
	listeners.forEach((notify) => notify());
}

export const useTheme = () => useSyncExternalStore(subscribe, getTheme, () => "system" as const);

const DARK_QUERY = "(prefers-color-scheme: dark)";
const subscribeResolved = (notify: () => void) => {
	const list = matchMedia(DARK_QUERY);
	list.addEventListener("change", notify);
	const unsubscribe = subscribe(notify);
	return () => {
		list.removeEventListener("change", notify);
		unsubscribe();
	};
};
/** What is on screen: the choice, or the system when there is none. */
export const useResolvedTheme = () =>
	useSyncExternalStore(
		subscribeResolved,
		() => {
			const theme = getTheme();
			return theme === "system" ? (matchMedia(DARK_QUERY).matches ? "dark" : "light") : theme;
		},
		() => "light" as const,
	);
