import Link from "next/link";
import { Toggles } from "@/features/preferences/toggles";
import { contactHref, Cta, type HeaderProps, Mark, sectionLinks, toggleLabels } from "./header-parts";
import { LanguageSwitch } from "./language-switch";

function Bar(props: HeaderProps & { withMark: boolean }) {
	const { t, locale, route, withMark } = props;
	return (
		<div className="nav glass">
			{withMark && <Mark t={t} locale={locale} />}
			<nav className="nav-links" aria-label={t.nav.label}>
				{sectionLinks(props).map(([label, href]) => (
					<Link key={href} href={href}>
						{label}
					</Link>
				))}
			</nav>
			<div className="nav-end">
				<div className="tools">
					<Toggles labels={toggleLabels(t)} />
				</div>
				<LanguageSwitch locale={locale} route={route} label={t.preferences.language} />
				<Cta href={contactHref(locale, route)}>{t.cta}</Cta>
			</div>
		</div>
	);
}

/** Desktop: glass bar on top. */
export function DesktopHeader(props: HeaderProps) {
	return (
		<header>
			<Bar {...props} withMark />
		</header>
	);
}

/** Tablet: the same bar at the bottom, the mark alone on top. */
export function TabletHeader(props: HeaderProps) {
	return (
		<header>
			<div className="topbar">
				<Mark t={props.t} locale={props.locale} />
			</div>
			<Bar {...props} withMark={false} />
		</header>
	);
}
