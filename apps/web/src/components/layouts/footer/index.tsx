import { Mail } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import logoOnLight from "../../../../public/brand/logo-horizontal-purple.svg";
import logoOnDark from "../../../../public/brand/logo-horizontal-warm-white.svg";
import { WhatsappLink } from "features/contact/whatsapp-link";
import { ReplayIntro } from "features/intro/replay-intro";
import { LanguageList } from "features/language/switch";
import { button } from "components/ui/button";
import { Leaf } from "components/ui/leaf";
import { CONTACT_EMAIL, whatsappUrl } from "lib/content/site";
import type { Locale } from "lib/i18n/constants";
import { pathFor, type RouteKey } from "lib/i18n/routes";

const fine = "flex min-h-11 items-center opacity-80 hover:opacity-100 active:opacity-60";

export default function Footer({ route }: { route: RouteKey | null }) {
	const t = useTranslations();
	const locale = useLocale() as Locale;
	const whatsapp = whatsappUrl();
	return (
		<footer className="flex flex-col items-start gap-8 bg-canvas px-4 pt-16 pb-30 text-ink sm:flex-row sm:flex-wrap sm:items-end sm:gap-x-16 sm:px-10 sm:pb-34 lg:px-[max(64px,calc((100vw-1280px)/2))] lg:pb-[calc(64px+env(safe-area-inset-bottom))]">
			<Image src={logoOnLight} alt={t("nav.home")} width={200} height={90} className="dark:hidden" />
			<Image src={logoOnDark} alt={t("nav.home")} width={200} height={90} className="hidden dark:block" />
			<div className="flex flex-wrap gap-3">
				<a className={button({ variant: "soft" })} href={`mailto:${CONTACT_EMAIL}`}>
					<Leaf>
						<Mail aria-hidden size={18} />
					</Leaf>
					{CONTACT_EMAIL}
				</a>
				{whatsapp && <WhatsappLink href={whatsapp} label={t("footer.whatsapp")} />}
			</div>
			<div className="grid w-full justify-items-start gap-x-7 gap-y-2 border-t border-ink/15 pt-6 text-[15px] sm:flex sm:flex-wrap sm:items-center">
				<Link className={fine} href={pathFor("legal:privacy", locale)}>
					{t("footer.privacy")}
				</Link>
				<Link className={fine} href={pathFor("legal:terms", locale)}>
					{t("footer.terms")}
				</Link>
				{route === "home" && <ReplayIntro label={t("intro.replay")} />}
				<div className="max-sm:mt-3 sm:ml-auto">
					<LanguageList route={route} label={t("preferences.language")} />
				</div>
			</div>
		</footer>
	);
}
