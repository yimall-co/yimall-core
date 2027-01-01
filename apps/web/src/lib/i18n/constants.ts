export const LOCALES = ["es", "en"] as const;
export type Locale = (typeof LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "es";
export const LANGUAGE_NAMES: Record<Locale, string> = { es: "Español", en: "English" };

/** Written only by an explicit choice, never from the browser language. */
export const LOCALE_COOKIE = "NEXT_LOCALE";
export const SUGGESTION_COOKIE = "yimall-suggestion-dismissed";
export const COOKIE_OPTIONS = { maxAge: 60 * 60 * 24 * 365, path: "/", sameSite: "lax" } as const;

export const isLocale = (value: string): value is Locale => (LOCALES as readonly string[]).includes(value);
