import { en } from "./en";
import { es, type Dictionary } from "./es";
import type { Locale } from "./locales";

export const getDictionary = (locale: Locale): Dictionary => (locale === "en" ? en : es);
export type { Dictionary };

/** Replaces `{key}` placeholders. */
export const fill = (template: string, values: Record<string, string | number>) =>
	template.replace(/\{(\w+)\}/g, (match, key: string) => String(values[key] ?? match));
