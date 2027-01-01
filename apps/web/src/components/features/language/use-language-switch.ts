"use client";

import { setCookie } from "cookies-next/client";
import { useRouter } from "next/navigation";
import { useLocale } from "next-intl";
import type { MouseEvent } from "react";
import { COOKIE_OPTIONS, type Locale, LOCALE_COOKIE } from "lib/i18n/constants";
import { withTransition } from "./transition";

/** Click handler of a link to the other language: stores the choice and changes without reload. */
export function useLanguageSwitch() {
	const router = useRouter();
	const current = useLocale();

	return (locale: Locale, href: string) => (event: MouseEvent<HTMLAnchorElement>) => {
		setCookie(LOCALE_COOKIE, locale, COOKIE_OPTIONS);
		// Modified clicks open a tab, as on any link.
		if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		event.preventDefault();
		if (locale !== current) withTransition(() => router.push(href, { scroll: false }));
	};
}
