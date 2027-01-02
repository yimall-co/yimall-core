import { readdirSync, readFileSync } from "node:fs";
import ts from "typescript";
import { describe, expect, test } from "vitest";
import { i18n, LANGUAGES, SOURCE_LANGUAGE } from "../src/i18n";
import "../src/i18n/account";
import "../src/i18n/consent";

const LOCALES = new URL("../src/locales/", import.meta.url);
const read = (language: string, file: string) => JSON.parse(readFileSync(new URL(`${language}/${file}`, LOCALES), "utf8")) as Record<string, unknown>;
const files = (language: string) => readdirSync(new URL(`${language}/`, LOCALES)).sort();
const PLURAL = /_(zero|one|two|few|many|other)$/;
/** «key» → its text. Plurals count as one key: each language has its own forms. */
const flat = (node: Record<string, unknown>, path = ""): [string, string][] =>
	Object.entries(node).flatMap(([key, value]) => (typeof value === "string" ? [[`${path}${key}`, value] as [string, string]] : flat(value as Record<string, unknown>, `${path}${key}.`)));
const shape = (language: string, file: string) =>
	Object.fromEntries(flat(read(language, file)).map(([key, text]) => [key.replace(PLURAL, ""), [...text.matchAll(/\{\{-?\s*([\w.]+)|<\/?(\w+)/g)].map((m) => m[1] ?? m[2]).sort()]));

describe("locales", () => {
	test("every folder is a registered language", () => {
		expect(readdirSync(LOCALES).sort()).toEqual([...LANGUAGES].sort());
		for (const language of LANGUAGES) for (const file of files(language)) expect(i18n.getResourceBundle(language, file.replace(".json", "")), file).toEqual(read(language, file));
	});
	test.each([...LANGUAGES])("%s has the files, keys, variables and tags of the source", (language) => {
		expect(files(language)).toEqual(files(SOURCE_LANGUAGE));
		for (const file of files(language)) expect(shape(language, file), file).toEqual(shape(SOURCE_LANGUAGE, file));
	});
	test.each([...LANGUAGES])("%s has no empty text", (language) => {
		for (const file of files(language)) for (const [key, text] of flat(read(language, file))) expect(text.trim(), `${file} ${key}`).not.toBe("");
	});
});

test("a received value is text: it neither runs a template nor is escaped twice", () => {
	const name = `$t(common:loading) {{title}} <b>"&`;
	expect(i18n.t("consent:title", { name })).toBe(`${name} quiere acceder a tu cuenta`);
});

/** Attributes that a person reads or hears. */
const SPOKEN = new Set(["label", "title", "help", "text", "note", "alt", "action", "link", "placeholder", "aria-label", "aria-description", "notice"]);
const BRAND = new Set(["Yimall"]);

test("no component has a text of its own", () => {
	const found: string[] = [];
	const src = new URL("../src/", import.meta.url);
	for (const file of readdirSync(src, { recursive: true, encoding: "utf8" }).filter((name) => name.endsWith(".tsx"))) {
		const source = ts.createSourceFile(file, readFileSync(new URL(file.replaceAll("\\", "/"), src), "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
		const report = (node: ts.Node, text: string) => {
			if (/\p{L}/u.test(text) && !BRAND.has(text.trim())) found.push(`${file}:${source.getLineAndCharacterOfPosition(node.getStart()).line + 1} ${text.trim()}`);
		};
		const strings = (node: ts.Node) => {
			if (ts.isStringLiteralLike(node)) report(node, node.text);
			// The condition of `a === "b" ? x : y` and the keys of `t("…")` are not texts.
			else if (ts.isConditionalExpression(node)) [node.whenTrue, node.whenFalse].forEach(strings);
			else if (ts.isTemplateExpression(node)) report(node, [node.head.text, ...node.templateSpans.map((span) => span.literal.text)].join(" "));
			else if (ts.isJsxExpression(node) && node.expression) strings(node.expression);
			else if (ts.isBinaryExpression(node)) strings(node.right);
		};
		const visit = (node: ts.Node): void => {
			if (ts.isJsxText(node)) report(node, node.text);
			else if (ts.isJsxAttribute(node) && SPOKEN.has(node.name.getText()) && node.initializer) strings(node.initializer);
			else if (ts.isJsxExpression(node) && !ts.isJsxAttribute(node.parent)) strings(node);
			else if (ts.isStringLiteralLike(node) && !ts.isImportDeclaration(node.parent) && /[áéíóúñ¿¡«]/i.test(node.text)) report(node, node.text);
			ts.forEachChild(node, visit);
		};
		visit(source);
	}
	expect([...new Set(found)]).toEqual([]);
});
