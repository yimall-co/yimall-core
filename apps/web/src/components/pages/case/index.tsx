import Image from "next/image";
import { useLocale, useTranslations } from "next-intl";
import { ContactSection } from "features/contact/section";
import { innerSection, section } from "components/ui/section";
import { lead, pageTitle, title } from "components/ui/typography";
import { cn } from "lib/cn";
import type { CaseStudy } from "lib/content/cases";
import type { Locale } from "lib/i18n/constants";
import MarketingLayout from "layouts/marketing";

/** Problem, what Yimall did, result and services involved (FR-014). */
export default function Case({ study }: { study: CaseStudy }) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	const text = study.text[locale];
	return (
		<MarketingLayout route={`case:${study.id}`}>
			<section data-hero className={cn(section, innerSection, "mesh")}>
				{study.ownProduct && <p className="mb-5 inline-block rounded-full border border-current px-3 py-1 text-xs font-semibold">{t("work.ownProduct")}</p>}
				<h1 className={pageTitle}>{text.title}</h1>
				<p className={cn(lead, "mt-6 mb-8")}>{text.summary}</p>
				<p className="font-semibold">
					{t("work.services")}: {study.services.map((id) => t(`services.items.${id}.name`)).join(", ")}
				</p>
			</section>
			<div className="relative aspect-video overflow-hidden bg-secondary max-sm:aspect-4/5">
				<Image src={study.image.src} alt={study.image.alt[locale]} fill sizes="100vw" preload fetchPriority="high" className="object-cover" />
			</div>
			<section className={cn(section, "grid gap-10 sm:grid-cols-3")}>
				{(
					[
						["problem", text.problem],
						["done", text.work],
						["result", text.result],
					] as const
				).map(([key, body]) => (
					<div key={key}>
						<h2 className={title}>{t(`work.${key}`)}</h2>
						<p className="mt-3">{body}</p>
					</div>
				))}
			</section>
			<ContactSection />
		</MarketingLayout>
	);
}
