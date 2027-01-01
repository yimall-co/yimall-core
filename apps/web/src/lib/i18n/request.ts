import { createI18n, type Messages } from "@better-i18n/next";
import { hasLocale } from "next-intl";
import { getRequestConfig } from "next-intl/server";
import { serverEnv } from "env/server";
import { routing } from "lib/i18n";
import { DEFAULT_LOCALE, type Locale } from "./constants";
import { mergeMessages } from "./merge";
import { LOCAL_MESSAGES as LOCAL } from "./messages";

/** Better i18n when a project is set; the repository messages otherwise and as fallback. */
const remote = serverEnv.BETTER_I18N_PROJECT
	? createI18n({ project: serverEnv.BETTER_I18N_PROJECT, defaultLocale: DEFAULT_LOCALE, staticData: LOCAL as unknown as Record<string, Messages> })
	: null;

export async function loadMessages(locale: Locale) {
	if (!remote) return LOCAL[locale];
	// Merged over the local copy, so a key missing on the platform never breaks a page (BR-008).
	return mergeMessages(LOCAL[locale], await remote.getMessages(locale));
}

export default getRequestConfig(async ({ requestLocale }) => {
	const requested = await requestLocale;
	const locale = hasLocale(routing.locales, requested) ? requested : DEFAULT_LOCALE;
	return { locale, messages: await loadMessages(locale) };
});
