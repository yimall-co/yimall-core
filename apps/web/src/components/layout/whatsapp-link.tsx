"use client";

import { MessageCircle } from "lucide-react";
import { trackContact } from "@/features/analytics/track";

/** Rendered only when the official number exists (OQ-002). */
export function WhatsappLink({ href, label, locale, service = "" }: { href: string; label: string; locale: string; service?: string }) {
	return (
		<a className="btn btn-soft" href={href} onClick={() => trackContact("whatsapp_opened", { page: location.pathname, locale, service })}>
			<span className="leaf">
				<MessageCircle aria-hidden size={18} />
			</span>
			{label}
		</a>
	);
}
