import { useLocale, useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { LanguageSuggestion } from "features/language/suggestion";
import { button } from "components/ui/button";
import { cn } from "lib/cn";
import { publishedCases } from "lib/content/cases";
import { products } from "lib/content/products";
import { type Locale, LOCALES } from "lib/i18n/constants";
import { LOCAL_MESSAGES } from "lib/i18n/messages";
import { pathFor, type RouteKey } from "lib/i18n/routes";
import Footer from "layouts/footer";
import Header from "layouts/header";

/** Header, content and footer shared by every public page. */
export default function MarketingLayout({ route, children }: { route: RouteKey | null; children: ReactNode }) {
	const t = useTranslations("nav");
	const locale = useLocale() as Locale;
	return (
		<>
			<a className={cn(button(), "sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50")} href="#contenido">
				{t("skip")}
			</a>
			<Header route={route} published={{ work: publishedCases().length > 0, products: products.length > 0 }} />
			<main id="contenido">{children}</main>
			<Footer route={route} />
			<LanguageSuggestion
				current={locale}
				offers={LOCALES.filter((l) => l !== locale).map((l) => ({ locale: l, href: pathFor(route ?? "home", l), ...LOCAL_MESSAGES[l].suggestion }))}
			/>
		</>
	);
}
