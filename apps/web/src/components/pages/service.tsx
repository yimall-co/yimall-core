import { PIECES } from "@/components/brand/shapes";
import { Contact } from "@/components/sections/contact";
import { Work } from "@/components/sections/work";
import { getDictionary } from "@/content";
import type { CaseStudy } from "@/content/cases";
import type { Locale } from "@/content/locales";
import { pathFor } from "@/content/routes";
import type { ServiceId } from "@/content/services";
import { SITE_URL } from "@/content/site";
import { JsonLd } from "./json-ld";

export type ServiceProps = { locale: Locale; service: ServiceId; cases: CaseStudy[] };

export function ServiceContent({ locale, service, cases, symbol }: ServiceProps & { symbol: "aside" | "inline" }) {
	const t = getDictionary(locale);
	const copy = t.services.items[service];
	return (
		<>
			<section className="section inner mesh">
				<svg className="piece" viewBox={PIECES[service].viewBox} aria-hidden="true">
					<path d={PIECES[service].d} />
				</svg>
				<span className="mb-3 block text-sm font-semibold">{copy.verb}</span>
				<h1>{copy.name}</h1>
				<p className="lead">{copy.text}</p>
				<a className="btn btn-accent" href="#contacto">
					{t.cta}
				</a>
			</section>
			<section className="section">
				<h2 className="display">{t.services.delivered}</h2>
				<ul className="list">
					{copy.deliverables.map((item) => (
						<li key={item}>{item}</li>
					))}
				</ul>
			</section>
			<Work t={t} locale={locale} cases={cases.filter((c) => c.services.includes(service))} title={t.services.cases} />
			<Contact t={t} locale={locale} symbol={symbol} service={service} />
			<JsonLd
				data={[
					{ "@type": "Service", name: copy.name, description: copy.text, url: `${SITE_URL}${pathFor(`service:${service}`, locale)}`, provider: { "@type": "Organization", name: "Yimall", url: SITE_URL } },
				]}
			/>
		</>
	);
}
