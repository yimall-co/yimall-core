"use client";

import { X } from "lucide-react";
import { useState, useSyncExternalStore } from "react";

type Props = { href: string; text: string; link: string; dismiss: string; lang: string };

const never = () => () => {};

/** Suggests the other language without ever redirecting (FR-031). */
export function LanguageSuggestion({ href, text, link, dismiss, lang }: Props) {
	const preferred = useSyncExternalStore(
		never,
		() => navigator.language.slice(0, 2),
		() => "",
	);
	const [closed, setClosed] = useState(false);
	if (closed || preferred !== lang) return null;
	return (
		<aside className="suggestion" lang={lang}>
			<span>{text}</span>
			<a className="flex min-h-11 items-center font-semibold underline" href={href} hrefLang={lang}>
				{link}
			</a>
			<button type="button" className="toggle" aria-label={dismiss} onClick={() => setClosed(true)}>
				<X aria-hidden size={18} />
			</button>
		</aside>
	);
}
