import { describe, expect, it, vi } from "vitest";
import { createRateLimiter } from "features/contact/actions/rate-limit";
import { type ContactInput, submitContact } from "features/contact/actions/submit";

const contact = {
	service: "software",
	name: "Ana",
	message: "Queremos lanzar una aplicación.",
	email: "ana@ejemplo.com",
	company: "Acme",
	phone: "+57 300 123 4567",
	consent: true,
};
const input = (patch: Partial<ContactInput> = {}): ContactInput => ({ ...contact, trap: "", elapsedMs: 20_000, ...patch });
const deps = (accepted = true) => ({
	deliver: vi.fn(async () => accepted),
	limiter: createRateLimiter({ limit: 5, windowMs: 3_600_000, now: () => 0 }),
	origin: "203.0.113.7",
});

describe("submitContact (US-007, BR-013)", () => {
	it("confirms only when the provider accepts the email (FR-022, FR-023)", async () => {
		const d = deps();
		await expect(submitContact(input(), d)).resolves.toEqual({ status: "sent" });
		expect(d.deliver).toHaveBeenCalledExactlyOnceWith(contact);
	});

	it("reports the failure when the provider rejects or throws (FR-024)", async () => {
		await expect(submitContact(input(), deps(false))).resolves.toEqual({ status: "failed" });
		const d = { ...deps(), deliver: vi.fn(async () => Promise.reject(new Error("down"))) };
		await expect(submitContact(input(), d)).resolves.toEqual({ status: "failed" });
	});

	it.each([
		["fills the trap field", { trap: "https://spam.example" }],
		["completes in two seconds", { elapsedMs: 2000 }],
	])("never delivers nor confirms a submission that %s (FR-027)", async (_, patch) => {
		const d = deps();
		await expect(submitContact(input(patch), d)).resolves.toEqual({ status: "failed" });
		expect(d.deliver).not.toHaveBeenCalled();
	});

	it("delivers five per hour per connection and discards the sixth", async () => {
		const d = deps();
		for (let i = 0; i < 5; i++) await expect(submitContact(input(), d)).resolves.toEqual({ status: "sent" });
		await expect(submitContact(input(), d)).resolves.toEqual({ status: "failed" });
		expect(d.deliver).toHaveBeenCalledTimes(5);
	});

	it("returns field errors without delivering (FR-021)", async () => {
		const d = deps();
		await expect(submitContact(input({ email: "ana@" }), d)).resolves.toMatchObject({ status: "invalid", errors: { email: "invalid" } });
		expect(d.deliver).not.toHaveBeenCalled();
	});

	it("writes no form data to the logs (NFR-010)", async () => {
		const spies = (["log", "info", "warn", "error"] as const).map((m) => vi.spyOn(console, m).mockImplementation(() => {}));
		await submitContact(input(), { ...deps(), deliver: vi.fn(async () => Promise.reject(new Error(contact.email))) });
		const written = spies.flatMap((s) => s.mock.calls).join(" ");
		for (const value of [contact.name, contact.email, contact.phone, contact.message]) expect(written).not.toContain(value);
		for (const spy of spies) spy.mockRestore();
	});
});

describe("rate limiter window", () => {
	it("frees the connection after one hour", () => {
		let now = 0;
		const limiter = createRateLimiter({ limit: 1, windowMs: 3_600_000, now: () => now });
		expect(limiter.take("a")).toBe(true);
		expect(limiter.take("a")).toBe(false);
		expect(limiter.take("b")).toBe(true);
		now = 3_600_001;
		expect(limiter.take("a")).toBe(true);
	});
});
