import { expect, test } from "@playwright/test";
import { AGENTS } from "./helpers";

const PAGES = ["/", "/en", "/servicios/software", "/servicios/contenido-y-video", "/en/services/marketing", "/legal/privacidad"];

test.describe("routing and search visibility (US-009 to US-011)", () => {
	for (const [device, userAgent] of Object.entries(AGENTS)) {
		test(`serves the ${device} presentation on the same URL`, async ({ request }) => {
			const response = await request.get("/", { headers: { "user-agent": userAgent } });
			expect(response.status()).toBe(200);
			expect(new URL(response.url()).pathname).toBe("/");
			expect(await response.text()).toContain(`data-device="${device}"`);
		});
	}

	// `next start` rewrites `Vary` on prerendered pages, dropping the value the proxy
	// appends. To verify on a Vercel preview (risk noted in WEB-ADR-002, kept by WEB-ADR-014).
	test.fixme("tells outer caches that the response depends on the user agent", async ({ request }) => {
		expect((await request.get("/")).headers().vary).toContain("User-Agent");
	});

	for (const path of PAGES) {
		test(`has the same content on every device: ${path}`, async ({ page }) => {
			const read = async (userAgent: string) => {
				const response = await page.request.get(path, { headers: { "user-agent": userAgent } });
				const html = await response.text();
				return page.evaluate((source) => {
					const doc = new DOMParser().parseFromString(source, "text/html");
					const all = (selector: string, read: (el: Element) => string) => [...doc.querySelectorAll(selector)].map(read);
					const text = (el: Element) => el.textContent!.replace(/\s+/g, " ").trim();
					return {
						lang: doc.documentElement.lang,
						title: doc.title,
						meta: all("meta[name], meta[property], link[rel=canonical], link[rel=alternate]", (el) => el.outerHTML).sort(),
						h1: all("h1", text),
						headings: all("main h2, main h3", text),
						main: all("main p, main li, main label", text),
						links: [...new Set(all("a[href]", (el) => el.getAttribute("href")!))].sort(),
						data: all('script[type="application/ld+json"]', text),
					};
				}, html);
			};
			await page.goto("/legal/terminos");
			const mobile = await read(AGENTS.mobile);
			expect(mobile.h1).toHaveLength(1);
			expect(await read(AGENTS.tablet)).toEqual(mobile);
			expect(await read(AGENTS.desktop)).toEqual(mobile);
		});
	}

	test("declares canonical and reciprocal hreflang (FR-032, FR-033)", async ({ page }) => {
		for (const path of ["/servicios/software", "/en/services/software"]) {
			await page.goto(path);
			await expect(page.locator("link[rel=canonical]")).toHaveAttribute("href", `https://yimall.co${path}`);
			await expect(page.locator('link[hreflang="es"]')).toHaveAttribute("href", "https://yimall.co/servicios/software");
			await expect(page.locator('link[hreflang="en"]')).toHaveAttribute("href", "https://yimall.co/en/services/software");
			await expect(page.locator('link[hreflang="x-default"]')).toHaveAttribute("href", "https://yimall.co/servicios/software");
		}
	});

	for (const [path, title, home] of [
		["/no-existe", "Esta página no existe", "/"],
		["/trabajo/caso-en-borrador", "Esta página no existe", "/"],
		["/es/mobile", "Esta página no existe", "/"],
		["/en/nothing-here", "This page does not exist", "/en"],
	] as const) {
		test(`answers 404 for ${path} (FR-016, FR-038)`, async ({ page }) => {
			const response = await page.goto(path);
			expect(response!.status()).toBe(404);
			await expect(page.locator("h1")).toHaveText(title);
			await expect(page.locator("main a")).toHaveAttribute("href", home);
		});
	}

	test("lists only published pages in the sitemap (FR-034)", async ({ request }) => {
		const xml = await (await request.get("/sitemap.xml")).text();
		expect([...xml.matchAll(/<loc>(.*?)<\/loc>/g)].map((m) => m[1]).sort()).toEqual([
			"https://yimall.co/",
			"https://yimall.co/en",
			"https://yimall.co/en/services/content-and-video",
			"https://yimall.co/en/services/marketing",
			"https://yimall.co/en/services/software",
			"https://yimall.co/servicios/contenido-y-video",
			"https://yimall.co/servicios/marketing",
			"https://yimall.co/servicios/software",
		]);
		expect(await (await request.get("/robots.txt")).text()).toContain("Sitemap: https://yimall.co/sitemap.xml");
	});

	test("does not download the other devices' code (FR-039)", async ({ page }) => {
		const scripts: Promise<string>[] = [];
		page.on("response", (r) => {
			if (r.url().endsWith(".js") && r.url().includes("/_next/")) scripts.push(r.text().catch(() => ""));
		});
		await page.goto("/legal/terminos", { waitUntil: "networkidle" });
		expect((await Promise.all(scripts)).join("")).not.toContain("data-starting-style:translate-y-full");
	});

	test("suggests the other language without redirecting (FR-031)", async ({ browser }) => {
		const context = await browser.newContext({ locale: "en-US" });
		const page = await context.newPage();
		await page.goto("/servicios/software");
		await expect(page.getByRole("link", { name: "View in English" })).toHaveAttribute("href", "/en/services/software");
		expect(new URL(page.url()).pathname).toBe("/servicios/software");
		await context.close();
	});
});
