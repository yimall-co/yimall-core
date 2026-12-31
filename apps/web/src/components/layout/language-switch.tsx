import { LANGUAGE_NAMES, LOCALES, type Locale } from "@/content/locales";
import { pathFor, type RouteKey } from "@/content/routes";
import { cn } from "@/lib/cn";

/**
 * Real links to the equivalent page (FR-030). A plain anchor reloads the
 * document, so `<html lang>` always matches what is shown.
 */
export function LanguageSwitch({ locale, route, label, full }: { locale: Locale; route: RouteKey | null; label: string; full?: boolean }) {
	return (
		<div className={cn("langs", full && "full")} role="group" aria-label={label}>
			{LOCALES.map((l) => (
				<a
					key={l}
					href={pathFor(route ?? "home", l)}
					lang={l}
					hrefLang={l}
					aria-label={LANGUAGE_NAMES[l]}
					aria-current={l === locale ? "true" : undefined}
				>
					{full ? LANGUAGE_NAMES[l] : l.toUpperCase()}
				</a>
			))}
		</div>
	);
}
