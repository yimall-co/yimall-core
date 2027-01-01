import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import { WhatsappLink } from "features/contact/whatsapp-link";
import { LanguageList, LanguageMenu } from "features/language/switch";
import { ThemeMenu, ThemeOptions } from "features/preferences/theme-select";
import { button } from "components/ui/button";
import { cn } from "lib/cn";
import { whatsappUrl } from "lib/content/site";
import type { Locale } from "lib/i18n/constants";
import { ActionBar, NavCta } from "./chrome";
import { MenuSheet } from "./menu-sheet-lazy";
import { contactHref, type HeaderProps, HeaderToggles, Mark, useSectionLinks } from "./parts";

function Menu({ showLabel, ...props }: HeaderProps & { showLabel?: boolean }) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	const links = useSectionLinks(props);
	const whatsapp = whatsappUrl();
	return (
		<MenuSheet label={t("nav.menu")} closeLabel={t("nav.close")} showLabel={showLabel}>
			{links.length > 0 && (
				<nav aria-label={t("nav.label")}>
					{links.map(([label, href]) => (
						<Link key={href} className="flex min-h-14 items-center border-b border-ink/15 text-[22px] font-semibold active:opacity-60" href={href}>
							{label}
						</Link>
					))}
				</nav>
			)}
			{whatsapp && (
				<div className="mt-4">
					<WhatsappLink href={whatsapp} label={t("footer.whatsapp")} />
				</div>
			)}
			<div className="mt-5">
				<LanguageList route={props.route} label={t("preferences.language")} />
			</div>
			<div className="mt-4">
				<ThemeOptions />
			</div>
			<div className="mt-3 grid gap-1">
				<HeaderToggles named />
			</div>
			<a className={cn(button({ variant: "light" }), "mt-6 w-full")} href={contactHref(locale, props.route)}>
				{t("cta")}
			</a>
		</MenuSheet>
	);
}

/** Mobile: preferences at the top, action bar within thumb reach and a bottom sheet. */
export function MobileHeader(props: HeaderProps) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	return (
		<header>
			<div data-nav className="absolute inset-x-4 top-[calc(16px+env(safe-area-inset-top))] z-5 flex items-center justify-between text-ink">
				<Mark />
				<div className="flex items-center gap-1">
					<HeaderToggles />
					{/* On the narrowest phones both live only in the sheet. */}
					<div className="flex items-center gap-1 max-[359px]:hidden">
						<ThemeMenu />
						<LanguageMenu route={props.route} label={t("preferences.language")} />
					</div>
					<Menu {...props} />
				</div>
			</div>
			<ActionBar>
				<Menu {...props} showLabel />
				<NavCta className="min-w-0 flex-1 px-3" href={contactHref(locale, props.route)}>
					{t("cta")}
				</NavCta>
			</ActionBar>
		</header>
	);
}
