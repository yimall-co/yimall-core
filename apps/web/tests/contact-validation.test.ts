import { describe, expect, it } from "vitest";
import { type ContactField, contactErrors, overLimit } from "features/contact/schema";

const valid = {
	service: "software",
	name: "Ana",
	message: "Queremos lanzar una aplicación.",
	email: "ana@ejemplo.com",
	company: "",
	phone: "",
	consent: true,
};

const errorOf = (field: ContactField, value: unknown) => contactErrors({ ...valid, [field]: value })[field];

describe("contact fields (US-006, SPEC section 12)", () => {
	it("accepts a complete contact", () => {
		expect(contactErrors(valid)).toEqual({});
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
		expect(errorOf(field, value)).toBe(code);
	});

	it.each(["", "+57 300 123 4567", "3001234567"])("accepts the optional phone %s", (phone) => {
		expect(errorOf("phone", phone)).toBeUndefined();
	});

	it("says how many characters are over, without trimming the text (US-006)", () => {
		expect(errorOf("message", "a".repeat(2012))).toBe("tooLong");
		expect(overLimit("message", "a".repeat(2012))).toBe(12);
	});

	it("accepts the launch offer (FR-061)", () => {
		expect(errorOf("service", "launch")).toBeUndefined();
	});

	it("treats a radio group with nothing checked as missing", () => {
		expect(errorOf("service", null)).toBe("required");
	});
});
