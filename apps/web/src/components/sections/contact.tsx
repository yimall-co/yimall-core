import type { Dictionary } from "@/content";
import type { Locale } from "@/content/locales";
import { pathFor } from "@/content/routes";
import { CONTACT_OPTIONS, type ContactOption } from "@/content/services";
import { whatsappUrl } from "@/content/site";
import { WhatsappLink } from "@/components/layout/whatsapp-link";
import { Stepper } from "@/features/contact/stepper";

export function Contact({ t, locale, symbol, service }: { t: Dictionary; locale: Locale; symbol: "aside" | "inline"; service?: ContactOption }) {
	const whatsapp = whatsappUrl();
	const options = Object.fromEntries(
		CONTACT_OPTIONS.map((id) => {
			const source = id === "launch" ? t.services.launch : t.services.items[id];
			return [id, { verb: source.verb, name: source.name }];
		}),
	) as Record<ContactOption, { verb: string; name: string }>;

	return (
		<section id="contacto" className="section mesh contact">
			<Stepper
				locale={locale}
				copy={t.contact}
				cta={t.cta}
				options={options}
				privacyHref={pathFor("legal:privacy", locale)}
				whatsapp={whatsapp}
				defaultService={service}
				symbol={symbol}
				intro={
					<>
						<h2 className="display">{t.contact.title}</h2>
						<p className="lead mt-5 mb-7">{t.contact.lead}</p>
					</>
				}
				after={
					whatsapp && (
						<WhatsappLink href={whatsapp} label={t.contact.whatsapp} locale={locale} service={service} />
					)
				}
			/>
		</section>
	);
}
