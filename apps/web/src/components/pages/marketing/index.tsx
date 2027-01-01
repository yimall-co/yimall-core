import { useLocale, useTranslations } from "next-intl";
import { ContactSection } from "features/contact/section";
import { Intro } from "features/intro";
import { DeviceDetector } from "components/device-detector";
import { JsonLd } from "components/ui/json-ld";
import type { CaseStudy } from "lib/content/cases";
import type { Product } from "lib/content/products";
import { CONTACT_EMAIL, SITE_URL } from "lib/content/site";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";
import MarketingLayout from "layouts/marketing";
import MarketingDesktop from "./desktop";
import MarketingMobile from "./mobile";
import MarketingTablet from "./tablet";

export type MarketingProps = { cases: CaseStudy[]; products: Product[] };

/** Hero, services, work, products and contact, skipping what has no content (FR-001). */
export default function Marketing(props: MarketingProps) {
	const t = useTranslations("meta");
	const locale = useLocale() as Locale;
	return (
		<MarketingLayout route="home">
			<DeviceDetector mobile={<MarketingMobile {...props} />} tablet={<MarketingTablet {...props} />} desktop={<MarketingDesktop {...props} />} />
			<ContactSection />
			<Intro />
			<JsonLd
				data={[
					{ "@type": "Organization", "@id": `${SITE_URL}/#organization`, name: "Yimall", url: SITE_URL, email: CONTACT_EMAIL, logo: `${SITE_URL}/icon-512.png` },
					{ "@type": "WebSite", name: "Yimall", url: `${SITE_URL}${pathFor("home", locale)}`, inLanguage: locale, description: t("home.description") },
				]}
			/>
		</MarketingLayout>
	);
}
