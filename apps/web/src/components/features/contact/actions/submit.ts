import type { SubmitResult } from "../dtos";
import { type ContactData, contactErrors, contactSchema, type ContactValues } from "../schema";

export type ContactInput = ContactValues & {
	/** Honeypot: people never see it. */
	trap: string;
	/** Time spent on the form. `null` without JavaScript. */
	elapsedMs: number | null;
};
/** Delivery port (WEB-ADR-012): resolves to `true` only if the provider accepted the email. */
export type DeliverContact = (contact: ContactData) => Promise<boolean>;

export async function submitContact(
	{ trap, elapsedMs, ...values }: ContactInput,
	{ deliver, limiter, origin }: { deliver: DeliverContact; limiter: { take(key: string): boolean }; origin: string },
): Promise<SubmitResult> {
	// Automated submissions are dropped, never confirmed: a person caught by
	// mistake must still learn that nothing arrived and use another channel.
	if (trap !== "" || (elapsedMs !== null && elapsedMs < 3000)) return { status: "failed" };

	const parsed = contactSchema.safeParse(values);
	if (!parsed.success) return { status: "invalid", errors: contactErrors(values) };
	if (!limiter.take(origin)) return { status: "failed" };

	try {
		return { status: (await deliver(parsed.data)) ? "sent" : "failed" };
	} catch {
		// The error may quote the form, so it is never logged (NFR-010).
		console.error("contact_delivery_failed");
		return { status: "failed" };
	}
}
