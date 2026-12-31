import { getDictionary } from "@/content";
import type { Locale } from "@/content/locales";
import type { LegalDoc } from "@/content/routes";

export type LegalProps = { locale: Locale; doc: LegalDoc };

/** One quiet reading column. The legal text itself is pending (OQ-005). */
export function LegalContent({ locale, doc }: LegalProps) {
	const t = getDictionary(locale);
	const { title, facts } = t.legal[doc];
	return (
		<>
			<section className="section inner mesh">
				<h1>{title}</h1>
			</section>
			<section className="section">
				<div className="prose">
					<p className="font-semibold">{t.legal.pending}</p>
					{facts.map((fact) => (
						<p key={fact} className="mt-4">
							{fact}
						</p>
					))}
				</div>
			</section>
		</>
	);
}
