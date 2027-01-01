import { describe, expect, it } from "vitest";
import { buildContactEmail } from "features/contact/actions/email";

describe("contact email (US-007, WEB-ADR-012)", () => {
	const contact = {
		service: "content" as const,
		name: "Ana",
		message: "Un video de producto.",
		email: "ana@ejemplo.com",
		company: "Acme",
		phone: "+57 300 123 4567",
		consent: true,
	};
	const email = buildContactEmail(contact, "Yimall <web@yimall.co>");

	it("goes to the official mailbox, with the person only as reply-to", () => {
		expect(email.to).toBe("hola@yimall.co");
		expect(email.from).toBe("Yimall <web@yimall.co>");
		expect(email.replyTo).toBe(contact.email);
	});

	it("carries every field and the data authorization", () => {
		for (const value of ["Contenido y video", "Ana", "ana@ejemplo.com", "Acme", "+57 300 123 4567", contact.message, "tratamiento de datos: sí"])
			expect(email.text).toContain(value);
	});
});
