import { z } from "zod";
import { CONTACT_OPTIONS } from "lib/content/services";

export const LIMITS = { name: 100, message: 2000, email: 254, company: 100 } as const;
export type ContactErrorCode = "required" | "invalid" | "tooLong";

const required = "required" satisfies ContactErrorCode;
const tooLong = "tooLong" satisfies ContactErrorCode;
const invalid = "invalid" satisfies ContactErrorCode;

const phoneDigits = (value: string) => value.replace(/\D/g, "").length;

/** SPEC section 12. The same schema runs in the browser and on the server. */
export const contactSchema = z.object({
	// A radio group with nothing checked arrives as `null`.
	service: z
		.string()
		.nullish()
		.transform((value) => value ?? "")
		.pipe(z.enum(CONTACT_OPTIONS, { error: required })),
	name: z.string().trim().min(1, required).max(LIMITS.name, tooLong),
	message: z.string().trim().min(1, required).max(LIMITS.message, tooLong),
	email: z
		.string()
		.trim()
		.min(1, required)
		.max(LIMITS.email, tooLong)
		.regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, invalid),
	company: z.string().trim().max(LIMITS.company, tooLong),
	phone: z
		.string()
		.trim()
		.refine((value) => !value || (/^\+?[\d ]+$/.test(value) && phoneDigits(value) >= 7 && phoneDigits(value) <= 15), invalid),
	consent: z.boolean().refine(Boolean, required),
});

export type ContactData = z.output<typeof contactSchema>;
export type ContactValues = z.input<typeof contactSchema>;
export type ContactField = keyof ContactData;
export type ContactErrors = Partial<Record<ContactField, ContactErrorCode>>;

/** What travels to the server: the fields plus the two anti-bot signals. */
export const submissionSchema = z.object({
	...Object.fromEntries(["service", "name", "message", "email", "company", "phone"].map((key) => [key, z.string().max(4000)])),
	consent: z.boolean(),
	trap: z.string().max(4000),
	elapsedMs: z.number().nullable(),
}) as unknown as z.ZodType<Record<Exclude<ContactField, "consent">, string> & { consent: boolean; trap: string; elapsedMs: number | null }>;

export function contactErrors(data: unknown): ContactErrors {
	const result = contactSchema.safeParse(data);
	if (result.success) return {};
	const errors: ContactErrors = {};
	for (const issue of result.error.issues) errors[issue.path[0] as ContactField] ??= issue.message as ContactErrorCode;
	return errors;
}

/** Characters over the limit: the text is never trimmed for the person (US-006). */
export const overLimit = (field: keyof typeof LIMITS, value: string) => Math.max(0, value.trim().length - LIMITS[field]);
