"use client";

import { MessageCircle } from "lucide-react";
import { useLocale } from "next-intl";
import { button } from "components/ui/button";
import { Leaf } from "components/ui/leaf";
import { trackContact } from "lib/analytics";

/** Rendered only when the official number exists (OQ-002). */
export function WhatsappLink({ href, label, service = "" }: { href: string; label: string; service?: string }) {
	const locale = useLocale();
	return (
		<a className={button({ variant: "soft" })} href={href} onClick={() => trackContact("whatsapp_opened", { page: location.pathname, locale, service })}>
			<Leaf>
				<MessageCircle aria-hidden size={18} />
			</Leaf>
			{label}
		</a>
	);
}
