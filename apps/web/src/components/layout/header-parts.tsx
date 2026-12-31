import Image from "next/image";
import Link from "next/link";
import type { ReactNode } from "react";
import element from "../../../public/brand/element-warm-white.svg";
import type { Dictionary } from "@/content";
import type { Locale } from "@/content/locales";
import { pathFor, type RouteKey } from "@/content/routes";

export type HeaderProps = {
	t: Dictionary;
	locale: Locale;
	route: RouteKey | null;
	/** Which optional sections have published content. */
	published: { work: boolean; products: boolean };
};

export const toggleLabels = (t: Dictionary) => ({
	sound: t.preferences.sound,
	motion: t.preferences.motion,
	on: t.preferences.on,
	off: t.preferences.off,
});

/** Pages without a contact section send the main action to the one on the home page. */
export const contactHref = (locale: Locale, route: RouteKey | null) =>
	route === null || route.startsWith("legal:") ? `${pathFor("home", locale)}#contacto` : "#contacto";

export const sectionLinks = ({ t, locale, published }: HeaderProps): [string, string][] => {
	const home = pathFor("home", locale);
	return [
		[t.nav.services, `${home}#servicios`],
		...(published.work ? [[t.nav.work, `${home}#trabajo`] as [string, string]] : []),
		...(published.products ? [[t.nav.products, `${home}#productos`] as [string, string]] : []),
	];
};

export const Mark = ({ t, locale }: Pick<HeaderProps, "t" | "locale">) => (
	<Link className="home" href={pathFor("home", locale)}>
		<Image src={element} alt={t.nav.home} width={36} height={36} data-mark />
	</Link>
);

export const Cta = ({ children, href }: { children: ReactNode; href: string }) => (
	<a className="btn btn-light" data-nav-cta href={href}>
		{children}
	</a>
);
