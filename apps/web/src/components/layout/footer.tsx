import { Mail } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import logo from "../../../public/brand/logo-horizontal-warm-white.svg";
import type { Dictionary } from "@/content";
import type { Locale } from "@/content/locales";
import { pathFor, type RouteKey } from "@/content/routes";
import { CONTACT_EMAIL, whatsappUrl } from "@/content/site";
import { ReplayIntro } from "@/features/intro/replay-intro";
import { LanguageSwitch } from "./language-switch";
import { WhatsappLink } from "./whatsapp-link";

export function Footer({ t, locale, route }: { t: Dictionary; locale: Locale; route: RouteKey | null }) {
	const whatsapp = whatsappUrl();
	return (
		<footer className="site">
			<Image src={logo} alt="Yimall" width={200} height={90} />
			<div className="flex flex-wrap gap-3">
				<a className="btn btn-soft" href={`mailto:${CONTACT_EMAIL}`}>
					<span className="leaf">
						<Mail aria-hidden size={18} />
					</span>
					{CONTACT_EMAIL}
				</a>
				{whatsapp && <WhatsappLink href={whatsapp} label={t.footer.whatsapp} locale={locale} />}
			</div>
			<div className="fine">
				{/* The section links are in the HTML of every presentation, the mobile one included (FR-037, FR-041). */}
				<Link href={`${pathFor("home", locale)}#servicios`}>{t.nav.services}</Link>
				<Link href={pathFor("legal:privacy", locale)}>{t.footer.privacy}</Link>
				<Link href={pathFor("legal:terms", locale)}>{t.footer.terms}</Link>
				{route === "home" && <ReplayIntro label={t.intro.replay} />}
				<LanguageSwitch locale={locale} route={route} label={t.preferences.language} full />
			</div>
		</footer>
	);
}
