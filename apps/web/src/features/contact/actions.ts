"use server";

import { headers } from "next/headers";
import { createDelivery } from "./delivery";
import { createRateLimiter } from "./rate-limit";
import type { ContactState } from "./state";
import { submitContact } from "./submit";

const limiter = createRateLimiter({ limit: 5, windowMs: 3_600_000 });

/** The only per-request server code of the portal (WEB-ADR-004). Nothing is stored (BR-009). */
export async function sendContact(_previous: ContactState, form: FormData): Promise<ContactState> {
	const text = (key: string) => String(form.get(key) ?? "").slice(0, 4000);
	const values = {
		service: text("service"),
		name: text("name"),
		message: text("message"),
		email: text("email"),
		company: text("company"),
		phone: text("phone"),
		consent: form.get("consent") === "on",
	};
	const elapsed = Number(form.get("elapsed") || NaN);
	const forwarded = (await headers()).get("x-forwarded-for");

	const result = await submitContact(
		{ ...values, trap: text("website"), elapsedMs: Number.isFinite(elapsed) ? elapsed : null },
		{ deliver: createDelivery(), limiter, origin: forwarded?.split(",")[0]?.trim() || "unknown" },
	);

	return { status: result.status, errors: result.status === "invalid" ? result.errors : {}, values };
}
