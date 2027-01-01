import { ArrowUpRight } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import { Leaf } from "components/ui/leaf";
import { section } from "components/ui/section";
import { display, title } from "components/ui/typography";
import type { CaseStudy } from "lib/content/cases";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";

/** One case per row, outside the bento. Renders nothing without published cases (FR-015). */
export function Work({ cases, heading }: { cases: CaseStudy[]; heading?: string }) {
	const t = useTranslations("work");
	const locale = useLocale() as Locale;
	if (cases.length === 0) return null;
	return (
		<section id="trabajo" className={section}>
			<h2 className={display}>{heading ?? t("title")}</h2>
			{cases.slice(0, 5).map((c) => (
				<Link key={c.id} className="group/cell mt-12 block active:opacity-60" href={pathFor(`case:${c.id}`, locale)}>
					<div className="relative aspect-video overflow-hidden bg-secondary max-sm:-mx-4 max-sm:aspect-4/5">
						<Image src={c.image.src} alt={c.image.alt[locale]} fill sizes="100vw" className="object-cover" />
					</div>
					<span className="mt-5 flex items-start justify-between gap-5">
						<span>
							<h3 className={title}>{c.text[locale].title}</h3>
							<p>{c.text[locale].summary}</p>
						</span>
						<Leaf className="size-12 bg-primary text-neutral">
							<ArrowUpRight aria-hidden size={18} />
						</Leaf>
					</span>
				</Link>
			))}
		</section>
	);
}
