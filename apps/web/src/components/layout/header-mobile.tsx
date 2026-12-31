import Link from "next/link";
import { whatsappUrl } from "@/content/site";
import { Toggles } from "@/features/preferences/toggles";
import { contactHref, Cta, type HeaderProps, Mark, sectionLinks, toggleLabels } from "./header-parts";
import { LanguageSwitch } from "./language-switch";
import { MenuSheet } from "./menu-sheet-lazy";
import { WhatsappLink } from "./whatsapp-link";

function Menu(props: HeaderProps & { showLabel?: boolean }) {
	const { t, locale, route, showLabel } = props;
	const whatsapp = whatsappUrl();
	return (
		<MenuSheet label={t.nav.menu} closeLabel={t.nav.close} showLabel={showLabel}>
			<nav aria-label={t.nav.label}>
				{sectionLinks(props).map(([label, href]) => (
					<Link key={href} className="sheet-link" href={href}>
						{label}
					</Link>
				))}
			</nav>
			{whatsapp && (
				<div className="mt-4">
					<WhatsappLink href={whatsapp} label={t.footer.whatsapp} locale={locale} />
				</div>
			)}
			<div className="mt-5">
				<LanguageSwitch locale={locale} route={route} label={t.preferences.language} full />
			</div>
			<div className="mt-3 grid gap-1">
				<Toggles labels={toggleLabels(t)} named />
			</div>
			<a className="btn btn-light mt-6 w-full" href={contactHref(locale, route)}>
				{t.cta}
			</a>
		</MenuSheet>
	);
}

/** Mobile: preferences at the top, action bar within thumb reach and a bottom sheet. */
export function MobileHeader(props: HeaderProps) {
	const { t, locale, route } = props;
	return (
		<header>
			<div className="topbar">
				<Mark t={t} locale={locale} />
				<div className="flex items-center gap-1">
					<Toggles labels={toggleLabels(t)} />
					<LanguageSwitch locale={locale} route={route} label={t.preferences.language} />
					<Menu {...props} />
				</div>
			</div>
			<div className="actionbar glass" data-hidden="true">
				<Menu {...props} showLabel />
				<Cta href={contactHref(locale, route)}>{t.cta}</Cta>
			</div>
		</header>
	);
}
