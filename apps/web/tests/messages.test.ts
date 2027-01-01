import { describe, expect, it } from "vitest";
import en from "messages/en.json";
import es from "messages/es.json";
import { mergeMessages } from "lib/i18n/merge";

const keys = (value: unknown, path = ""): string[] =>
	value !== null && typeof value === "object"
		? Object.entries(value).flatMap(([key, child]) => keys(child, `${path}.${key}`))
		: [path];

describe("messages (FR-029, BR-008)", () => {
	it("has every key in both languages", () => {
		expect(keys(en).sort()).toEqual(keys(es).sort());
	});

	it("takes remote texts over the repository ones", () => {
		expect(mergeMessages({ a: "local", b: { c: "local" } }, { b: { c: "remote" } })).toEqual({ a: "local", b: { c: "remote" } });
	});

	it("keeps the repository text when the platform has it empty or with another shape", () => {
		const local = { a: "local", list: ["one", "two"] };
		expect(mergeMessages(local, { a: "", list: "one" })).toEqual(local);
		expect(mergeMessages(local, {})).toEqual(local);
	});
});
