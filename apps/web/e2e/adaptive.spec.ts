import { devices, expect, test } from "@playwright/test";
import { collectErrors, ownAddress, skipIntro } from "./helpers";

const desktop = { width: 1440, height: 900 };
const phone = { width: 390, height: 844 };

test.beforeEach(async ({ page }) => {
	await skipIntro(page);
	await ownAddress(page);
});

const menu = "header button[aria-label='Menú']";

test("switches the composition when the window is resized (US-011)", async ({ page }) => {
	await page.goto("/");
	await expect(page.locator(menu)).toHaveCount(0);
	await page.setViewportSize(phone);
	await expect(page.locator(menu)).toBeVisible();
	const left = await page.locator("h1").evaluate((el) => el.getBoundingClientRect().left);
	expect(left).toBeLessThan(24);
	await page.setViewportSize(desktop);
	await expect(page.locator(menu)).toHaveCount(0);
});

test.describe("on a phone user agent", () => {
	test.use({ userAgent: devices["Pixel 7"].userAgent });

	test("uses the desktop composition in a wide window", async ({ page }) => {
		await page.goto("/");
		await expect(page.locator(menu)).toHaveCount(0);
		await expect(page.locator("header [data-nav-cta]")).toBeVisible();
	});
});

test("keeps the answers of the form across a resize (FR-054)", async ({ page }) => {
	await page.goto("/#contacto");
	await expect(page.locator("form[data-ready]")).toBeAttached();
	await page.locator('input[value="software"]').check();
	await page.getByRole("button", { name: "Siguiente" }).click();
	await page.locator("#contact-name").fill("Ana");
	await page.setViewportSize(phone);
	await expect(page.locator("#contact-name")).toHaveValue("Ana");
	await expect(page.getByText("Paso 2 de 5")).toBeVisible();
});

test("shows no services link in the header for now", async ({ page }) => {
	for (const size of [desktop, { width: 820, height: 1180 }, phone]) {
		await page.setViewportSize(size);
		await page.goto("/");
		await expect(page.locator("header").getByRole("link", { name: "Servicios" })).toHaveCount(0);
	}
});

test.describe("language", () => {
	test.use({ locale: "en-US" });

	test("does not suggest again once the suggestion is closed", async ({ page }) => {
		await page.goto("/");
		await page.getByRole("button", { name: "Dismiss" }).click();
		await page.reload();
		await expect(page.locator("form[data-ready]")).toBeAttached();
		await expect(page.getByRole("link", { name: "View in English" })).toHaveCount(0);
	});

	test("remembers the chosen language in a cookie and takes the root to it", async ({ page, context }) => {
		await page.goto("/servicios/software");
		await page.locator("footer").getByRole("link", { name: "English" }).click();
		await expect(page).toHaveURL(/\/en\/services\/software$/);
		expect((await context.cookies()).find((c) => c.name === "NEXT_LOCALE")?.value).toBe("en");

		await page.goto("/");
		await expect(page).toHaveURL(/\/en$/);

		// A shared Spanish link is respected; choosing Spanish brings the root back.
		await page.goto("/servicios/software");
		await expect(page).toHaveURL(/\/servicios\/software$/);
		await expect(page.getByRole("link", { name: "View in English" })).toHaveCount(0);
		await page.locator("footer").getByRole("link", { name: "Español" }).click();
		await page.goto("/");
		await expect(page).not.toHaveURL(/\/en$/);
	});
});

for (const [name, size] of [["desktop", desktop], ["tablet", { width: 820, height: 1180 }], ["mobile", phone]] as const) {
	test(`keeps the headline tight and the bento aligned on ${name}`, async ({ page }) => {
		await page.setViewportSize(size);
		await page.goto("/", { waitUntil: "networkidle" });
		const ratio = await page.locator("h1").evaluate((el) => parseFloat(getComputedStyle(el).lineHeight) / parseFloat(getComputedStyle(el).fontSize));
		expect(ratio).toBeCloseTo(1, 1);
		// The leading cell starts where the section text starts: padding lives inside the cell only.
		const heading = await page.locator("#servicios h2").boundingBox();
		const cell = await page.locator("#servicios [data-cell]").first().boundingBox();
		expect(cell!.x).toBeCloseTo(heading!.x, 0);
	});
}

test.describe("language suggestion placement", () => {
	test.use({ locale: "en-US" });

	for (const path of ["/", "/servicios/software"]) {
		for (const [name, size] of [["desktop", desktop], ["tablet", { width: 820, height: 1180 }], ["mobile", phone]] as const) {
			test(`never covers the headline on ${name} ${path}`, async ({ page }) => {
				await page.setViewportSize(size);
				await page.goto(path, { waitUntil: "networkidle" });
				const pill = await page.locator("aside[lang=en]").boundingBox();
				const heading = await page.locator("h1").boundingBox();
				expect(pill!.y + pill!.height).toBeLessThanOrEqual(heading!.y);
			});
		}
	}
});

test.describe("language switch without reload (FR-030)", () => {
	const loaded = "window.__sameDocument";

	test("keeps the document, the scroll, the answers and the preferences", async ({ page }) => {
		const errors = collectErrors(page);
		await page.goto("/#contacto");
		await expect(page.locator("form[data-ready]")).toBeAttached();
		await page.getByRole("switch", { name: "Animaciones" }).click();
		await page.locator('input[value="software"]').check();
		await page.getByRole("button", { name: "Siguiente" }).click();
		await page.locator("#contact-name").fill("Ana");
		await page.evaluate(`${loaded} = true`);
		const english = page.locator("footer").getByRole("link", { name: "English" });
		await english.scrollIntoViewIfNeeded();
		const before = await page.evaluate(() => scrollY);
		await english.click();

		await expect(page).toHaveURL(/\/en$/);
		await expect(page.locator("html")).toHaveAttribute("lang", "en");
		expect(await page.evaluate(loaded)).toBe(true);
		await expect(page.locator("html")).toHaveClass(/\bjs\b/);
		await expect(page.locator("html")).toHaveClass(/\bstill\b/);
		await expect(page.locator("h1")).toContainText("We build your product.");
		await expect(page.locator("#contact-name")).toHaveValue("Ana");
		await expect(page.getByText("Step 2 of 5")).toBeVisible();
		expect(Math.abs((await page.evaluate(() => scrollY)) - before)).toBeLessThan(200);

		// Back to Spanish: the root must not bounce to English with the old cookie.
		await page.locator("footer").getByRole("link", { name: "Español" }).click();
		await expect(page).toHaveURL(/:\d+\/$/);
		await expect(page.locator("html")).toHaveAttribute("lang", "es");
		expect(await page.evaluate(loaded)).toBe(true);
		expect(errors).toEqual([]);
	});

	test("switches from the header of an inner page", async ({ page }) => {
		await page.goto("/servicios/software");
		await page.evaluate(`${loaded} = true`);
		await page.locator("header").getByRole("button", { name: /^Idioma/ }).click();
		await page.getByRole("menuitem", { name: "English" }).click();
		await expect(page).toHaveURL(/\/en\/services\/software$/);
		await expect(page.locator("h1")).toHaveText("Software");
		await expect(page.getByText("What we deliver")).toBeVisible();
		expect(await page.evaluate(loaded)).toBe(true);
	});
});

test.describe("section transitions", () => {
	for (const [name, size] of [["desktop", desktop], ["tablet", { width: 820, height: 1180 }], ["mobile", phone]] as const) {
		test(`joins sections with curves that cover no content on ${name}`, async ({ page }) => {
			await page.setViewportSize(size);
			for (const [path, joins] of [["/", 2], ["/servicios/software", 2], ["/legal/privacidad", 2]] as const) {
				await page.goto(path, { waitUntil: "networkidle" });
				await expect(page.locator("main [data-bridge]")).toHaveCount(joins);
				const covered = await page.evaluate(() => {
					const curves = [...document.querySelectorAll("main [data-bridge] svg")].map((el) => el.getBoundingClientRect());
					return [...document.querySelectorAll("main h1, main h2, main h3, main p, main a, main button, main label, main li")]
						.filter((el) => {
							const box = el.getBoundingClientRect();
							return box.height > 0 && !el.closest("[aria-hidden]") && curves.some((c) => box.top < c.bottom - 1 && box.bottom > c.top + 1);
						})
						.map((el) => `${el.tagName} ${el.textContent!.trim().slice(0, 30)}`);
				});
				expect(covered, path).toEqual([]);
			}
		});
	}
});

test.describe("language switch polish (FR-030)", () => {
	/** Counts view transitions without changing how they behave. */
	const spy = () => {
		const original = document.startViewTransition?.bind(document);
		if (!original) return;
		document.startViewTransition = (update) => {
			(window as unknown as { __transitions: number }).__transitions = ((window as unknown as { __transitions?: number }).__transitions ?? 0) + 1;
			return original(update);
		};
	};
	const transitions = (page: import("@playwright/test").Page) =>
		page.evaluate(() => (window as unknown as { __transitions?: number }).__transitions ?? 0);
	const english = (page: import("@playwright/test").Page) => page.locator("footer").getByRole("link", { name: "English" });

	test("animates the change of language", async ({ page }) => {
		const errors = collectErrors(page);
		await page.addInitScript(spy);
		await page.goto("/", { waitUntil: "networkidle" });
		await english(page).click();
		await expect(page.locator("html")).toHaveAttribute("lang", "en");
		expect(await transitions(page)).toBe(1);
		// The current language does nothing, and never freezes the screen.
		await english(page).click();
		expect(await transitions(page)).toBe(1);
		expect(errors).toEqual([]);
	});

	test("changes at once with animations off (BR-011)", async ({ page }) => {
		await page.addInitScript(spy);
		await page.goto("/", { waitUntil: "networkidle" });
		await page.getByRole("switch", { name: "Animaciones" }).click();
		await english(page).click();
		await expect(page.locator("html")).toHaveAttribute("lang", "en");
		expect(await transitions(page)).toBe(0);
	});

	test("runs the first-paint script once: a client render leaves it inert", async ({ page }) => {
		// Playwright's text filters skip scripts, so read the type from the DOM.
		const type = () =>
			page.evaluate(() => [...document.scripts].find((script) => script.textContent!.includes('getItem("yimall-intro")'))?.getAttribute("type"));
		await page.goto("/", { waitUntil: "networkidle" });
		expect(await type()).toBe("text/javascript");
		await english(page).click();
		await expect(page.locator("html")).toHaveAttribute("lang", "en");
		await expect.poll(type).toBe("text/plain");
	});
});

test.describe("language switch from the mobile menu", () => {
	test.use({ userAgent: devices["Pixel 7"].userAgent, viewport: phone, hasTouch: true, isMobile: true });

	test("closes the sheet and changes without reload", async ({ page }) => {
		const errors = collectErrors(page);
		await page.goto("/", { waitUntil: "networkidle" });
		await page.evaluate("window.__sameDocument = true");
		await page.locator("header button[aria-label='Menú']").click();
		await page.getByRole("dialog").getByRole("link", { name: "English" }).click();
		await expect(page.locator("html")).toHaveAttribute("lang", "en");
		await expect(page.getByRole("dialog")).toHaveCount(0);
		await expect(page.locator("h1")).toContainText("We build your product.");
		expect(await page.evaluate("window.__sameDocument")).toBe(true);
		// The new page takes taps: nothing of the sheet or the transition is left over it.
		await page.locator("header button[aria-label='Menu']").click();
		await expect(page.getByRole("dialog")).toBeVisible();
		expect(errors).toEqual([]);
	});
});
