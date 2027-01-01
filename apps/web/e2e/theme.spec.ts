import AxeBuilder from "@axe-core/playwright";
import { devices, expect, type Page, test } from "@playwright/test";
import { collectErrors, skipIntro } from "./helpers";

const DEEP = "rgb(28, 8, 50)";
const WARM = "rgb(245, 241, 235)";
const page_ = (page: Page) => expect(page.locator("body"));
const choose = async (page: Page, name: string) => {
	await page.locator("header").getByRole("button", { name: /^Tema/ }).click();
	await page.getByRole("menuitemradio", { name }).click();
};

test.beforeEach(async ({ page }) => skipIntro(page));

for (const [scheme, surface, logo] of [["light", WARM, "-purple"], ["dark", DEEP, "warm-white"]] as const) {
	test(`follows a ${scheme} system until the person chooses`, async ({ browser }) => {
		const context = await browser.newContext({ colorScheme: scheme });
		const page = await context.newPage();
		await skipIntro(page);
		await page.goto("/");
		await page_(page).toHaveCSS("background-color", surface);
		await expect(page.locator("footer")).toHaveCSS("background-color", surface);
		await expect(page.locator("footer img:visible")).toHaveAttribute("src", new RegExp(logo));
		await context.close();
	});

	test(`has no accessibility violation in the ${scheme} theme`, async ({ browser }) => {
		const context = await browser.newContext({ colorScheme: scheme, reducedMotion: "reduce" });
		const page = await context.newPage();
		for (const path of ["/", "/servicios/software", "/legal/privacidad"]) {
			await page.goto(path, { waitUntil: "networkidle" });
			const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"]).analyze();
			expect(violations.map((v) => `${path} ${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
		}
		await context.close();
	});
}

test("keeps the chosen theme across reload and language, and can return to the system", async ({ page }) => {
	const errors = collectErrors(page);
	await page.goto("/", { waitUntil: "networkidle" });
	await choose(page, "Oscuro");
	await page_(page).toHaveCSS("background-color", DEEP);
	await page.reload({ waitUntil: "networkidle" });
	await page_(page).toHaveCSS("background-color", DEEP);
	await page.locator("footer").getByRole("link", { name: "English" }).click();
	await expect(page.locator("html")).toHaveAttribute("lang", "en");
	await page_(page).toHaveCSS("background-color", DEEP);
	await page.locator("header").getByRole("button", { name: /^Theme/ }).click();
	await page.getByRole("menuitemradio", { name: "System" }).click();
	await page_(page).toHaveCSS("background-color", WARM);
	expect(errors).toEqual([]);
});

test("redraws the 3D scene with the colors of the new theme", async ({ page }) => {
	const errors = collectErrors(page);
	await page.goto("/");
	await expect(page.locator("[data-hero-art]")).toHaveAttribute("data-scene", "ready", { timeout: 15_000 });
	await choose(page, "Oscuro");
	await expect(page.locator("[data-hero-art]")).toHaveAttribute("data-scene", "ready", { timeout: 15_000 });
	await expect(page.locator("[data-hero] canvas")).toHaveCount(1);
	expect(errors).toEqual([]);
});

test("lists languages in a menu under their own names, with the keyboard (FR-030)", async ({ page }) => {
	await page.goto("/", { waitUntil: "networkidle" });
	const trigger = page.locator("header").getByRole("button", { name: "Idioma: Español" });
	await trigger.press("Enter");
	const items = page.getByRole("menu").getByRole("menuitem");
	await expect(items).toHaveText(["Español", "English"]);
	await expect(items.first()).toHaveAttribute("aria-current", "true");
	await expect(items.last()).toHaveAttribute("href", "/en");
	await page.keyboard.press("Escape");
	await expect(trigger).toBeFocused();
	// The footer keeps plain links in the HTML, for people without scripts and search engines.
	const html = await (await page.request.get("/")).text();
	expect(html).toMatch(/<a[^>]+hrefLang="en"[^>]+href="\/en"/i);
});

test.describe("on a phone", () => {
	test.use({ userAgent: devices["Pixel 7"].userAgent, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

	test("fits theme and language in the header, and repeats both in the sheet", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const overflow = await page.evaluate(() => [...document.querySelectorAll("header button")].some((el) => el.getBoundingClientRect().right > innerWidth));
		expect(overflow).toBe(false);
		await page.locator("header button[aria-label='Menú']").click();
		const sheet = page.getByRole("dialog");
		await expect(sheet.getByRole("link", { name: "English" })).toBeVisible();
		await sheet.getByRole("radio", { name: "Oscuro" }).click();
		await page_(page).toHaveCSS("background-color", DEEP);
	});
});

test.describe("preference buttons (US-017)", () => {
	const NONE = "rgba(0, 0, 0, 0)";
	const button = (page: Page, name: string) => page.locator("header").getByRole("switch", { name });

	test("tell their state with the icon, never with a background", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		// On: the plain icon, no circle, like the theme and language buttons beside it.
		await button(page, "Sonido").click();
		await page.mouse.move(0, 600);
		for (const name of ["Sonido", "Animaciones"]) await expect(button(page, name)).toHaveCSS("background-color", NONE);
		await expect(button(page, "Animaciones").locator("path[data-slash]")).toHaveCount(0);
		// Off: the same icon, struck through.
		await button(page, "Sonido").click();
		await button(page, "Animaciones").click();
		await expect(button(page, "Sonido").locator("svg.lucide-volume-off")).toHaveCount(1);
		await expect(button(page, "Animaciones").locator("svg.lucide-sparkles path[data-slash]")).toHaveCount(1);
	});

	test("show the circle only while pointing, the same on every button", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const all = [
			button(page, "Sonido"),
			button(page, "Animaciones"),
			page.locator("header").getByRole("button", { name: /^Tema/ }),
			page.locator("header").getByRole("button", { name: /^Idioma/ }),
		];
		const hovered: string[] = [];
		for (const control of all) {
			await control.hover();
			await expect(control).not.toHaveCSS("background-color", NONE);
			await page.waitForTimeout(300);
			hovered.push(await control.evaluate((el) => getComputedStyle(el).backgroundColor));
		}
		expect(new Set(hovered).size).toBe(1);
	});
});
