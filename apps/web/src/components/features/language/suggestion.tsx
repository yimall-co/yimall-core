"use client";

import { getCookie, setCookie } from "cookies-next/client";
import { X } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import Link from "next/link";
import { useState, useSyncExternalStore } from "react";
import { COOKIE_OPTIONS, type Locale, LOCALE_COOKIE, SUGGESTION_COOKIE } from "lib/i18n/constants";
import { useLanguageSwitch } from "./use-language-switch";

/** What one language says to offer itself. */
export type Offer = { locale: Locale; href: string; text: string; link: string; dismiss: string };

const never = () => () => {};

/** The first language of the browser that the portal speaks, if it is not the current one. */
const preferredOffer = (offers: Offer[], current: Locale) => {
	for (const tag of navigator.languages) {
		const code = tag.slice(0, 2);
		if (code === current) return null;
		const offer = offers.find((o) => o.locale === code);
		if (offer) return offer;
	}
	return null;
};

/**
 * Suggests another language without redirecting (FR-031). It stays away once
 * closed, and once the person has chosen a language.
 */
export function LanguageSuggestion({ current, offers }: { current: Locale; offers: Offer[] }) {
	const switchTo = useLanguageSwitch();
	const offer = useSyncExternalStore(
		never,
		() => (getCookie(LOCALE_COOKIE) || getCookie(SUGGESTION_COOKIE) ? null : preferredOffer(offers, current)),
		() => null,
	);
	const [closed, setClosed] = useState(false);

	return (
		<AnimatePresence>
			{offer && !closed && (
				// Not fixed: it scrolls away and never hides a control (WCAG 2.4.11).
				<m.aside
					lang={offer.locale}
					exit={{ opacity: 0, y: -8 }}
					className="intro-wait:invisible intro-playing:invisible absolute top-[calc(64px+env(safe-area-inset-top))] right-4 z-19 flex items-center gap-x-3 rounded-full bg-card pr-1 pl-4 text-sm text-ink shadow-soft sm:top-[calc(84px+env(safe-area-inset-top))] sm:right-10 lg:top-25 lg:right-[max(64px,calc((100vw-1280px)/2))]"
				>
					<span className="max-sm:hidden">{offer.text}</span>
					<Link prefetch={false} scroll={false} className="flex min-h-11 items-center font-semibold underline" href={offer.href} hrefLang={offer.locale} onClick={switchTo(offer.locale, offer.href)}>
						{offer.link}
					</Link>
					<button
						type="button"
						className="grid size-11 cursor-pointer place-items-center rounded-full active:opacity-60"
						aria-label={offer.dismiss}
						onClick={() => {
							setCookie(SUGGESTION_COOKIE, "1", COOKIE_OPTIONS);
							setClosed(true);
						}}
					>
						<X aria-hidden size={18} />
					</button>
				</m.aside>
			)}
		</AnimatePresence>
	);
}
