import { useTranslations } from "next-intl";
import { Bridge } from "components/ui/bridge";
import { innerSection, section } from "components/ui/section";
import { pageTitle } from "components/ui/typography";
import { cn } from "lib/cn";
import type { LegalDoc } from "lib/i18n/routes";
import MarketingLayout from "layouts/marketing";

/** One quiet reading column, without background ribbons (DESIGN.md). The legal text is pending (OQ-005). */
export default function Legal({ doc }: { doc: LegalDoc }) {
	const t = useTranslations("legal");
	return (
		<MarketingLayout route={`legal:${doc}`}>
			<section data-hero className={cn(section, innerSection, "mesh")}>
				<h1 className={pageTitle}>{t(`${doc}.title`)}</h1>
			</section>
			<Bridge />
			<section className={section}>
				<div className="max-w-[70ch]">
					<p className="font-semibold">{t("pending")}</p>
					{(t.raw(`${doc}.facts`) as string[]).map((fact) => (
						<p key={fact} className="mt-4">
							{fact}
						</p>
					))}
				</div>
			</section>
			<Bridge flip />
		</MarketingLayout>
	);
}
