"use client";

import { Menu } from "@base-ui/react/menu";
import { Check, Globe } from "lucide-react";
import Link from "next/link";
import { useLocale } from "next-intl";
import { cn } from "lib/cn";
import { LANGUAGE_NAMES, type Locale, LOCALES } from "lib/i18n/constants";
import { pathFor, type RouteKey } from "lib/i18n/routes";
import { ICON_BUTTON, MENU_ITEM, MENU_POPUP } from "ui/menu";
import { useLanguageSwitch } from "./use-language-switch";

type Props = { route: RouteKey | null; label: string };

/** Props of a link to the equivalent page: each language named in itself, no flags. */
function useLanguageLinks(route: RouteKey | null) {
	const locale = useLocale() as Locale;
	const switchTo = useLanguageSwitch();
	return LOCALES.map((l) => {
		const href = pathFor(route ?? "home", l);
		return {
			locale: l,
			current: l === locale,
			name: LANGUAGE_NAMES[l],
			props: { href, lang: l, hrefLang: l, "aria-current": l === locale ? ("true" as const) : undefined, onClick: switchTo(l, href) },
		};
	});
}

/** Header: the current language opens the list, so any number of them fits. */
export function LanguageMenu({ route, label }: Props) {
	const locale = useLocale() as Locale;
	const links = useLanguageLinks(route);
	return (
		<Menu.Root>
			<Menu.Trigger className={cn("inline-flex h-11 cursor-pointer items-center gap-1.5 rounded-full px-2.5 text-sm font-semibold transition-[background-color] duration-(--duration-feedback) active:opacity-60", ICON_BUTTON)} aria-label={`${label}: ${LANGUAGE_NAMES[locale]}`}>
				<Globe aria-hidden size={18} />
				{locale.toUpperCase()}
			</Menu.Trigger>
			<Menu.Portal>
				<Menu.Positioner sideOffset={8} align="end" className="z-50">
					<Menu.Popup className={MENU_POPUP}>
						{links.map((link) => (
							// Prefetching `/` would cache the redirect of the current cookie.
							<Menu.LinkItem key={link.locale} {...link.props} closeOnClick className={MENU_ITEM} render={<Link href={link.props.href} prefetch={false} scroll={false} />}>
								{link.name}
								{link.current && <Check aria-hidden size={18} className="ml-auto" />}
							</Menu.LinkItem>
						))}
					</Menu.Popup>
				</Menu.Positioner>
			</Menu.Portal>
		</Menu.Root>
	);
}

/** Footer and bottom sheet: plain links, in the HTML, wrapping as languages are added. */
export function LanguageList({ route, label }: Props) {
	const links = useLanguageLinks(route);
	return (
		<nav aria-label={label} className="flex flex-wrap gap-2">
			{links.map((link) => (
				<Link
					key={link.locale}
					{...link.props}
					prefetch={false}
					scroll={false}
					className={cn("flex min-h-11 items-center rounded-full px-4 text-sm font-semibold inset-ring inset-ring-ink/25 active:opacity-60", link.current && "bg-ink text-canvas")}
				>
					{link.name}
				</Link>
			))}
		</nav>
	);
}
