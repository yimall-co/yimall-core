import { getDictionary } from "@/content";
import type { CaseStudy } from "@/content/cases";
import type { Locale } from "@/content/locales";
import type { Product } from "@/content/products";
import { pathFor } from "@/content/routes";
import { CONTACT_EMAIL, SITE_URL } from "@/content/site";
import { Contact } from "@/components/sections/contact";
import { Hero } from "@/components/sections/hero";
import { Products } from "@/components/sections/products";
import { Services } from "@/components/sections/services";
import { Work } from "@/components/sections/work";
import { Intro } from "@/features/intro/intro";
import { JsonLd } from "./json-ld";

export type HomeProps = { locale: Locale; cases: CaseStudy[]; products: Product[] };

/** Hero, services, work, products and contact, skipping what has no content (FR-001). */
export function HomeContent({ locale, cases, products, symbol }: HomeProps & { symbol: "aside" | "inline" }) {
	const t = getDictionary(locale);
	return (
		<>
			<Hero t={t} hasWork={cases.length > 0} />
			<Services t={t} locale={locale} />
			<Work t={t} locale={locale} cases={cases} />
			<Products t={t} locale={locale} products={products} />
			<Contact t={t} locale={locale} symbol={symbol} />
			<Intro labels={{ skip: t.intro.skip, sound: t.preferences.sound, motion: t.preferences.motion, on: t.preferences.on, off: t.preferences.off }} />
			<JsonLd
				data={[
					{ "@type": "Organization", "@id": `${SITE_URL}/#organization`, name: "Yimall", url: SITE_URL, email: CONTACT_EMAIL, logo: `${SITE_URL}/icon-512.png` },
					{ "@type": "WebSite", name: "Yimall", url: `${SITE_URL}${pathFor("home", locale)}`, inLanguage: locale, description: t.meta.home.description },
				]}
			/>
		</>
	);
}
