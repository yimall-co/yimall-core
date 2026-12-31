import { track } from "@vercel/analytics";

/** Closed list of events, never with form data (FR-047, US-014). */
export function trackContact(event: "contact_submitted" | "whatsapp_opened", data: { page: string; locale: string; service: string }) {
	track(event, data);
}
