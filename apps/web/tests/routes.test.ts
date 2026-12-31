import { describe, expect, it } from "vitest";
import { pathFor, publishedRoutes, resolvePath } from "@/content/routes";

describe("route table (FR-029, FR-030, WEB-ADR-003)", () => {
	it.each([
		["/", "es", ""],
		["/en", "en", ""],
		["/servicios/software", "es", "services/software"],
		["/servicios/contenido-y-video", "es", "services/content"],
		["/en/services/content-and-video", "en", "services/content"],
		["/legal/privacidad", "es", "legal/privacy"],
		["/en/legal/terms", "en", "legal/terms"],
	])("resolves %s", (pathname, locale, internal) => {
		expect(resolvePath(pathname)).toEqual({ locale, internal });
	});

	it.each(["/es", "/en/", "/es/mobile", "/en/mobile", "/no-existe", "/trabajo/caso-en-borrador", "/services/software", "/en/servicios/software"])(
		"rejects %s",
		(pathname) => {
			expect(resolvePath(pathname)).toBeNull();
		},
	);

	it("gives the equivalent page in the other language", () => {
		expect(pathFor("service:software", "en")).toBe("/en/services/software");
		expect(pathFor("home", "es")).toBe("/");
	});

	it("lists only published routes, with no case while there is none (FR-015, FR-034)", () => {
		expect(publishedRoutes().some((key) => key.startsWith("case:"))).toBe(false);
		expect(publishedRoutes()).toHaveLength(6);
	});
});
