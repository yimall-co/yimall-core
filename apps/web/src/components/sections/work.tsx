import { ArrowUpRight } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import type { Dictionary } from "@/content";
import type { CaseStudy } from "@/content/cases";
import type { Locale } from "@/content/locales";

/** One case per row, outside the bento. Renders nothing without published cases (FR-015). */
export function Work({ t, locale, cases, title }: { t: Dictionary; locale: Locale; cases: CaseStudy[]; title?: string }) {
	if (cases.length === 0) return null;
	const base = locale === "es" ? "/trabajo" : "/en/work";
	return (
		<section id="trabajo" className="section">
			<h2 className="display">{title ?? t.work.title}</h2>
			{cases.slice(0, 5).map((c) => (
				<Link key={c.id} className="case" href={`${base}/${c.slug[locale]}`}>
					<div className="case-media">
						<Image src={c.image.src} alt={c.image.alt[locale]} fill sizes="100vw" className="object-cover" />
					</div>
					<span className="mt-5 flex items-start justify-between gap-5">
						<span>
							<h3 className="title">{c.text[locale].title}</h3>
							<p>{c.text[locale].summary}</p>
						</span>
						<span className="leaf !size-12">
							<ArrowUpRight aria-hidden size={18} />
						</span>
					</span>
				</Link>
			))}
		</section>
	);
}
