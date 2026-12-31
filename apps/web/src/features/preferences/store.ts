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
