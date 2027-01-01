import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import { button } from "components/ui/button";
import { innerSection, section } from "components/ui/section";
import { lead, pageTitle } from "components/ui/typography";
import { cn } from "lib/cn";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";
import MarketingLayout from "layouts/marketing";

export default function NotFound() {
	const t = useTranslations("notFound");
	const locale = useLocale() as Locale;
	return (
		<MarketingLayout route={null}>
			<section data-hero className={cn(section, innerSection, "mesh mesh-flush min-h-155")}>
				<h1 className={pageTitle}>{t("title")}</h1>
				<p className={cn(lead, "mt-6 mb-8")}>{t("text")}</p>
				<Link className={button({ variant: "accent" })} data-accent href={pathFor("home", locale)}>
					{t("home")}
				</Link>
			</section>
		</MarketingLayout>
	);
}
