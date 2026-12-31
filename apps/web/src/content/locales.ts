export const LOCALES = ["es", "en"] as const;
export type Locale = (typeof LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "es";
export const LANGUAGE_NAMES: Record<Locale, string> = { es: "Español", en: "English" };

export const isLocale = (value: string): value is Locale => (LOCALES as readonly string[]).includes(value);
