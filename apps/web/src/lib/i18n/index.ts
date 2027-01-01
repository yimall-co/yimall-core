import { defineRouting } from "next-intl/routing";
import { COOKIE_OPTIONS, DEFAULT_LOCALE, LOCALE_COOKIE, LOCALES } from "./constants";

/** Public paths live in `./routes`, which also feeds the proxy and the sitemap. */
export const routing = defineRouting({
	locales: LOCALES,
	defaultLocale: DEFAULT_LOCALE,
	localePrefix: "as-needed",
	localeCookie: { name: LOCALE_COOKIE, maxAge: COOKIE_OPTIONS.maxAge },
});
