import "server-only";
import { Resend } from "resend";
import { serverEnv } from "env/server";
import { buildContactEmail } from "./email";
import type { DeliverContact } from "./submit";

/** The only place that knows the provider (WEB-ADR-012). */
export function createDelivery(env = serverEnv): DeliverContact {
	const fake = env.VERCEL_ENV === "production" ? undefined : env.CONTACT_DELIVERY_FAKE;
	if (fake) return async () => fake === "accept";

	return async (contact) => {
		if (!env.RESEND_API_KEY || !env.RESEND_FROM) {
			console.error("contact_delivery_not_configured");
			return false;
		}
		const { data, error } = await new Resend(env.RESEND_API_KEY).emails.send(buildContactEmail(contact, env.RESEND_FROM));
		// Only the error name: messages from the provider may quote the form.
		if (error) console.error("contact_delivery_rejected", error.name);
		return !error && Boolean(data?.id);
	};
}
