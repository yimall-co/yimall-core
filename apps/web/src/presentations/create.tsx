import type { ComponentType, ReactNode } from "react";
import { Footer } from "@/components/layout/footer";
import type { HeaderProps } from "@/components/layout/header-parts";
import { LanguageSuggestion } from "@/components/layout/language-suggestion";
import { NavBehavior } from "@/components/layout/nav-behavior";
import { CaseContent, type CaseProps } from "@/components/pages/case";
import { HomeContent, type HomeProps } from "@/components/pages/home";
import { LegalContent, type LegalProps } from "@/components/pages/legal";
import { NotFoundContent } from "@/components/pages/not-found";
import { ServiceContent, type ServiceProps } from "@/components/pages/service";
import { getDictionary } from "@/content";
import { publishedCases } from "@/content/cases";
import type { Locale } from "@/content/locales";
import { products } from "@/content/products";
import { pathFor, type RouteKey } from "@/content/routes";

type Composition = { Header: ComponentType<HeaderProps>; symbol: "aside" | "inline" };

/** A device presentation: its own navigation and placement over shared content (WEB-ADR-002). */
export function createPresentation({ Header, symbol }: Composition) {
	function Frame({ locale, route, children }: { locale: Locale; route: RouteKey | null; children: ReactNode }) {
		const t = getDictionary(locale);
		const other = locale === "es" ? "en" : "es";
		const published = { work: publishedCases().length > 0, products: products.length > 0 };
		return (
			<>
				<a className="btn sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50" href="#contenido">
					{t.nav.skip}
				</a>
				<Header t={t} locale={locale} route={route} published={published} />
				<main id="contenido">{children}</main>
				<Footer t={t} locale={locale} route={route} />
				<LanguageSuggestion {...getDictionary(locale).suggestion} href={pathFor(route ?? "home", other)} />
				<NavBehavior />
			</>
		);
	}

	return {
		Home: (props: HomeProps) => (
			<Frame locale={props.locale} route="home">
				<HomeContent {...props} symbol={symbol} />
			</Frame>
		),
		Service: (props: ServiceProps) => (
			<Frame locale={props.locale} route={`service:${props.service}`}>
				<ServiceContent {...props} symbol={symbol} />
			</Frame>
		),
		CaseStudy: (props: CaseProps) => (
			<Frame locale={props.locale} route={`case:${props.study.id}`}>
				<CaseContent {...props} symbol={symbol} />
			</Frame>
		),
		Legal: (props: LegalProps) => (
			<Frame locale={props.locale} route={`legal:${props.doc}`}>
				<LegalContent {...props} />
			</Frame>
		),
		NotFound: (props: { locale: Locale }) => (
			<Frame locale={props.locale} route={null}>
				<NotFoundContent {...props} />
			</Frame>
		),
	};
}
