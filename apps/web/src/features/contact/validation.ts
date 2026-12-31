import { isContactOption } from "@/content/services";

export type ContactData = {
	service: string;
	name: string;
	message: string;
	email: string;
	company: string;
	phone: string;
	consent: boolean;
};
export type ContactField = keyof ContactData;
export type FieldError =
	| { code: "required" }
	| { code: "invalid" }
	| { code: "tooLong"; over: number; max: number };
export type ContactErrors = Partial<Record<ContactField, FieldError>>;

export const LIMITS = { name: 100, message: 2000, email: 254, company: 100 } as const;

const tooLong = (value: string, max: number): FieldError | null =>
	value.length > max ? { code: "tooLong", over: value.length - max, max } : null;

/** SPEC section 12. Runs in the browser for each step and on the server before delivery. */
export function validateField<F extends ContactField>(field: F, value: ContactData[F]): FieldError | null {
	if (field === "consent") return value ? null : { code: "required" };
	const text = String(value).trim();
	switch (field) {
		case "service":
			return isContactOption(text) ? null : { code: "required" };
		case "name":
		case "message":
			return text ? tooLong(text, LIMITS[field as "name" | "message"]) : { code: "required" };
		case "email":
			if (!text) return { code: "required" };
			return tooLong(text, LIMITS.email) ?? (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(text) ? null : { code: "invalid" });
		case "company":
			return tooLong(text, LIMITS.company);
		case "phone": {
			if (!text) return null;
			const digits = text.replace(/\D/g, "").length;
			return /^\+?[\d ]+$/.test(text) && digits >= 7 && digits <= 15 ? null : { code: "invalid" };
		}
		default:
			return null;
	}
}

export function validateContact(data: ContactData): ContactErrors {
	const errors: ContactErrors = {};
	for (const field of Object.keys(data) as ContactField[]) {
		const error = validateField(field, data[field]);
		if (error) errors[field] = error;
	}
	return errors;
}
