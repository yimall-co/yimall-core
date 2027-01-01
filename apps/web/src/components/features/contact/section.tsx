import { useLocale, useTranslations } from "next-intl";
import { Bridge } from "components/ui/bridge";
import { display, lead } from "components/ui/typography";
import { section } from "components/ui/section";
import { cn } from "lib/cn";
import type { ContactOption } from "lib/content/services";
import { whatsappUrl } from "lib/content/site";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";
import { Stepper } from "./stepper";
import { WhatsappLink } from "./whatsapp-link";

/**
 * Outside the device detector and responsive on its own: resizing the window
 * must not remount the form and lose the answers (FR-054).
 */
export function ContactSection({ service }: { service?: ContactOption }) {
	const t = useTranslations("contact");
	const locale = useLocale() as Locale;
	const whatsapp = whatsappUrl();

	return (
		<>
		<Bridge flip />
		<section id="contacto" className={cn(section, "mesh mesh-flush grid gap-12 lg:grid-cols-[5fr_7fr] lg:gap-20")}>
			<Stepper
				privacyHref={pathFor("legal:privacy", locale)}
				whatsapp={whatsapp}
				defaultService={service}
				intro={
					<>
						<h2 className={display}>{t("title")}</h2>
						<p className={cn(lead, "mt-5 mb-7")}>{t("lead")}</p>
					</>
				}
				after={whatsapp && <WhatsappLink href={whatsapp} label={t("whatsapp")} service={service} />}
			/>
		</section>
		</>
	);
}
