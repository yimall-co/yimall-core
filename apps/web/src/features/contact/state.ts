import type { ContactData, ContactErrors } from "./validation";

export type ContactState = { status: "idle" | "sent" | "failed" | "invalid"; errors: ContactErrors; values: ContactData };

export const EMPTY_CONTACT: ContactData = {
	service: "",
	name: "",
	message: "",
	email: "",
	company: "",
	phone: "",
	consent: false,
};
