import { describe, expect, it } from "vitest";
import { validateContact, validateField } from "@/features/contact/validation";

const valid = {
	service: "software",
	name: "Ana",
	message: "Queremos lanzar una aplicación.",
	email: "ana@ejemplo.com",
	company: "",
	phone: "",
	consent: true,
};

describe("contact fields (US-006, SPEC section 12)", () => {
	it("accepts a complete contact", () => {
		expect(validateContact(valid)).toEqual({});
	});

	it.each([
		["service", "", "required"],
		["service", "ads", "required"],
		["name", "   ", "required"],
		["name", "a".repeat(101), "tooLong"],
		["message", "", "required"],
		["email", "ana@", "invalid"],
		["email", `${"a".repeat(250)}@b.co`, "tooLong"],
		["company", "a".repeat(101), "tooLong"],
		["phone", "12345", "invalid"],
		["phone", "1".repeat(16), "invalid"],
		["phone", "300-123-4567", "invalid"],
		["consent", false, "required"],
	] as const)("rejects %s = %s", (field, value, code) => {
		expect(validateField(field, value)?.code).toBe(code);
	});

	it.each(["", "+57 300 123 4567", "3001234567"])("accepts the optional phone %s", (phone) => {
		expect(validateField("phone", phone)).toBeNull();
	});

	it("says how many characters are over, without trimming the text (US-006)", () => {
		expect(validateField("message", "a".repeat(2012))).toEqual({ code: "tooLong", over: 12, max: 2000 });
	});

	it("accepts the launch offer (FR-061)", () => {
		expect(validateField("service", "launch")).toBeNull();
	});
});
