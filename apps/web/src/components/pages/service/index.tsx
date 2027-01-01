import { useLocale, useTranslations } from "next-intl";
import { ContactSection } from "features/contact/section";
import { Work } from "features/marketing/work";
import { Bridge, Flow } from "components/ui/bridge";
import { button } from "components/ui/button";
import { JsonLd } from "components/ui/json-ld";
import { PIECES } from "components/ui/logo/shapes";
import { innerSection, section } from "components/ui/section";
import { display, lead, pageTitle } from "components/ui/typography";
import { cn } from "lib/cn";
import type { CaseStudy } from "lib/content/cases";
import type { ServiceId } from "lib/content/services";
import { SITE_URL } from "lib/content/site";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";
import MarketingLayout from "layouts/marketing";

/** Same content and order on every device, so one responsive component is enough. */
export default function Service({ service, cases }: { service: ServiceId; cases: CaseStudy[] }) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	const name = t(`services.items.${service}.name`);
	const text = t(`services.items.${service}.text`);
	return (
		<MarketingLayout route={`service:${service}`}>
			<section data-hero className={cn(section, innerSection, "mesh")}>
				<svg
					className="pointer-events-none absolute -z-1 fill-outline max-sm:-right-[22%] max-sm:-bottom-[18%] max-sm:h-[60%] max-sm:opacity-45 sm:top-[12%] sm:-right-[4%] sm:h-[110%] sm:opacity-90"
					viewBox={PIECES[service].viewBox}
					aria-hidden="true"
				>
					<path d={PIECES[service].d} />
				</svg>
				<span className="mb-3 block text-sm font-semibold">{t(`services.items.${service}.verb`)}</span>
				<h1 className={pageTitle}>{name}</h1>
				<p className={cn(lead, "mt-6 mb-8")}>{text}</p>
				<a className={button({ variant: "accent" })} data-accent href="#contacto">
					{t("cta")}
				</a>
			</section>
			<Bridge />
			<section className={cn(section, "isolate")}>
				<Flow />
				<h2 className={display}>{t("services.delivered")}</h2>
				<ul className="mt-8 max-w-[900px]">
					{(t.raw(`services.items.${service}.deliverables`) as string[]).map((item) => (
						<li key={item} className="border-t border-ink/15 py-5 text-[clamp(20px,2.4vw,28px)] font-semibold">
							{item}
						</li>
					))}
				</ul>
			</section>
			<Work cases={cases.filter((c) => c.services.includes(service))} heading={t("services.cases")} />
			<ContactSection service={service} />
			<JsonLd data={[{ "@type": "Service", name, description: text, url: `${SITE_URL}${pathFor(`service:${service}`, locale)}`, provider: { "@type": "Organization", name: "Yimall", url: SITE_URL } }]} />
		</MarketingLayout>
	);
}
