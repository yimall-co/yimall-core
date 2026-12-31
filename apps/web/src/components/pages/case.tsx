import Image from "next/image";
import { Contact } from "@/components/sections/contact";
import { getDictionary } from "@/content";
import type { CaseStudy } from "@/content/cases";
import type { Locale } from "@/content/locales";

export type CaseProps = { locale: Locale; study: CaseStudy };

/** Problem, what Yimall did, result and services involved (FR-014). */
export function CaseContent({ locale, study, symbol }: CaseProps & { symbol: "aside" | "inline" }) {
	const t = getDictionary(locale);
	const text = study.text[locale];
	return (
		<>
			<section className="section inner mesh">
				{study.ownProduct && <p className="mb-5 inline-block rounded-full border border-current px-3 py-1 text-xs font-semibold">{t.work.ownProduct}</p>}
				<h1>{text.title}</h1>
				<p className="lead">{text.summary}</p>
				<p className="font-semibold">
					{t.work.services}: {study.services.map((id) => t.services.items[id].name).join(", ")}
				</p>
			</section>
			<div className="case-media">
				<Image src={study.image.src} alt={study.image.alt[locale]} fill sizes="100vw" preload fetchPriority="high" className="object-cover" />
			</div>
			<section className="section facts">
				{(
					[
						[t.work.problem, text.problem],
						[t.work.done, text.work],
						[t.work.result, text.result],
					] as const
				).map(([title, body]) => (
					<div key={title}>
						<h2 className="title">{title}</h2>
						<p className="mt-3">{body}</p>
					</div>
				))}
			</section>
			<Contact t={t} locale={locale} symbol={symbol} />
		</>
	);
}
