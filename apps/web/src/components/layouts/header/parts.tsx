import Image from "next/image";
import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import elementOnLight from "../../../../public/brand/element-purple.svg";
import elementOnDark from "../../../../public/brand/element-warm-white.svg";
import { Toggles } from "features/preferences/toggles";
import type { Locale } from "lib/i18n/constants";
import { pathFor, type RouteKey } from "lib/i18n/routes";

export type HeaderProps = {
	route: RouteKey | null;
	/** Which optional sections have published content. */
	published: { work: boolean; products: boolean };
};

/** Pages without a contact section send the main action to the one on the home page. */
export const contactHref = (locale: Locale, route: RouteKey | null) =>
	route === null || route.startsWith("legal:") ? `${pathFor("home", locale)}#contacto` : "#contacto";

/**
 * Published sections. "Servicios" is left out of the header for now, at the
 * owner's request (FR-008).
 */
export function useSectionLinks({ published }: HeaderProps): [string, string][] {
	const t = useTranslations("nav");
	const home = pathFor("home", useLocale() as Locale);
	return [
		...(published.work ? [[t("work"), `${home}#trabajo`] as [string, string]] : []),
		...(published.products ? [[t("products"), `${home}#productos`] as [string, string]] : []),
	];
}

export function Mark() {
	const t = useTranslations("nav");
	const locale = useLocale() as Locale;
	return (
		<Link className="-ml-1 grid size-11 flex-none place-items-center rounded-full" href={pathFor("home", locale)}>
			<span data-mark className="block size-9 intro-playing:invisible">
				<Image src={elementOnLight} alt={t("home")} width={36} height={36} className="dark:hidden" />
				<Image src={elementOnDark} alt={t("home")} width={36} height={36} className="hidden dark:block" />
			</span>
		</Link>
	);
}

export function HeaderToggles({ named }: { named?: boolean }) {
	const t = useTranslations("preferences");
	return <Toggles labels={{ sound: t("sound"), motion: t("motion"), on: t("on"), off: t("off") }} named={named} />;
}
