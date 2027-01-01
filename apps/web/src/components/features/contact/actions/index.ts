"use server";

import { headers } from "next/headers";
import type { FormState, SubmitResult } from "../dtos";
import { submissionSchema } from "../schema";
import { createDelivery } from "./delivery";
import { createRateLimiter } from "./rate-limit";
import { type ContactInput, submitContact } from "./submit";

const limiter = createRateLimiter({ limit: 5, windowMs: 3_600_000 });

/** The only per-request server code of the portal (WEB-ADR-004). Nothing is stored (BR-009). */
async function deliverSubmission(input: ContactInput): Promise<SubmitResult> {
	const forwarded = (await headers()).get("x-forwarded-for");
	return submitContact(input, { deliver: createDelivery(), limiter, origin: forwarded?.split(",")[0]?.trim() || "unknown" });
}

/** Called by the client through TanStack Query. Server actions are public: parse first. */
export async function sendContact(payload: unknown): Promise<SubmitResult> {
	const parsed = submissionSchema.safeParse(payload);
	return parsed.success ? deliverSubmission(parsed.data) : { status: "failed" };
}

/** Plain form post, for browsers without JavaScript (FR-056). */
export async function sendContactForm(_previous: FormState, form: FormData): Promise<FormState> {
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
	const result = await deliverSubmission({ ...values, trap: text("website"), elapsedMs: null } as ContactInput);
	return { status: result.status, errors: result.status === "invalid" ? result.errors : {}, values: values as FormState["values"] };
}
