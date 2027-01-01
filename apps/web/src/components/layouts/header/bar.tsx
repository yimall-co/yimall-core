import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import { LanguageMenu } from "features/language/switch";
import { ThemeMenu } from "features/preferences/theme-select";
import type { Locale } from "lib/i18n/constants";
import { NavCta } from "./chrome";
import { contactHref, type HeaderProps, HeaderToggles, useSectionLinks } from "./parts";

/** Links, preferences, language and main action of the tablet and desktop bars. */
export function BarContent(props: HeaderProps) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	const links = useSectionLinks(props);
	return (
		<>
			{links.length > 0 && (
				<nav className="flex gap-7 text-[15px] font-semibold" aria-label={t("nav.label")}>
					{links.map(([label, href]) => (
						<Link key={href} className="inline-flex min-h-11 items-center active:opacity-60" href={href}>
							{label}
						</Link>
					))}
				</nav>
			)}
			<div className="ml-auto flex items-center gap-3 lg:gap-5">
				<div className="flex gap-1">
					<HeaderToggles />
					<ThemeMenu />
				</div>
				<LanguageMenu route={props.route} label={t("preferences.language")} />
				<NavCta href={contactHref(locale, props.route)}>{t("cta")}</NavCta>
			</div>
		</>
	);
}
