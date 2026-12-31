import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { AGENTS, collectErrors, skipIntro } from "./helpers";

// A slow load skips the intro by design (WEB-ADR-010), and parallel workers can be that slow.
test.describe.configure({ retries: 2 });

test("plays the intro once, can be skipped and replayed (US-016)", async ({ page }) => {
	const errors = collectErrors(page);
	await page.goto("/");
	const skip = page.getByRole("button", { name: "Saltar intro" });
	await expect(skip).toBeVisible();
	await skip.click();
	await expect(page.locator(".intro-canvas")).toHaveCount(0);
	await expect(page.locator("h1")).toBeVisible();
	await page.reload({ waitUntil: "networkidle" });
	await expect(skip).toHaveCount(0);
	await page.getByRole("button", { name: "Repetir la intro" }).click();
	await expect(skip).toBeVisible();
	await expect(skip).toHaveCount(0, { timeout: 5000 });
	expect(errors).toEqual([]);
});

test("shows no intro and loads no 3D with reduced motion (FR-045)", async ({ browser }) => {
	const context = await browser.newContext({ reducedMotion: "reduce" });
	const page = await context.newPage();
	await page.goto("/", { waitUntil: "networkidle" });
	await expect(page.locator("canvas")).toHaveCount(0);
	await expect(page.locator(".symbol")).toBeVisible();
	await context.close();
});

test("replaces the still image with the 3D scene, and back when motion is off (FR-005)", async ({ page }) => {
	const errors = collectErrors(page);
	await skipIntro(page);
	await page.goto("/");
	await expect(page.locator(".hero-art")).toHaveAttribute("data-scene", "ready", { timeout: 15_000 });
	await page.screenshot({ path: "test-results/hero-3d.png" });
	await page.getByRole("switch", { name: "Animaciones" }).click();
	await expect(page.locator(".hero canvas")).toHaveCount(0);
	await expect(page.locator(".symbol")).toBeVisible();
	expect(errors).toEqual([]);
});

test("starts silent and remembers both choices (FR-058, FR-060)", async ({ page }) => {
	await skipIntro(page);
	await page.goto("/");
	const sound = page.getByRole("switch", { name: "Sonido" });
	await expect(sound).not.toBeChecked();
	await sound.click();
	await page.getByRole("switch", { name: "Animaciones" }).click();
	await page.reload();
	await expect(sound).toBeChecked();
	await expect(page.getByRole("switch", { name: "Animaciones" })).not.toBeChecked();
	await expect(page.locator("html")).toHaveClass(/still/);
});

for (const [device, userAgent] of Object.entries(AGENTS)) {
	test.describe(`${device} presentation`, () => {
		test.use({ userAgent });

		for (const width of [320, 768, 1024, 1440]) {
			test(`has no horizontal scroll at ${width}px (FR-042)`, async ({ page }) => {
				await skipIntro(page);
				for (const path of ["/", "/en", "/servicios/contenido-y-video", "/legal/privacidad", "/no-existe"]) {
					await page.setViewportSize({ width, height: 800 });
					await page.goto(path);
					const overflow = await page.evaluate(() => {
						// `overflow-x: clip` hides the scrollbar, so look for content past the edge.
						const out = [...document.querySelectorAll("main a, main button, main p, main h1, main h2, main h3, main li, main label, main input, main textarea, header a, header button, footer a, footer button")];
						return out
							.filter((el) => {
								const box = el.getBoundingClientRect();
								const visible = box.width > 1 && getComputedStyle(el).visibility === "visible" && !el.closest(".trap, .sr-only");
								return visible && (box.right > innerWidth + 1 || box.left < -1);
							})
							.map((el) => `${el.tagName} ${el.textContent?.trim().slice(0, 30)}`);
					});
					expect(overflow, path).toEqual([]);
				}
			});
		}

		test("has no detectable accessibility violation (NFR-009)", async ({ browser }) => {
			const context = await browser.newContext({ userAgent, reducedMotion: "reduce" });
			const page = await context.newPage();
			for (const path of ["/", "/servicios/software", "/legal/privacidad", "/no-existe"]) {
				await page.goto(path);
				const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"]).analyze();
				expect(violations.map((v) => `${path} ${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
			}
			await context.close();
		});
	});
}

test("keeps one mango element on screen: the navigation takes it when the hero leaves", async ({ page }) => {
	await skipIntro(page);
	await page.goto("/");
	const cta = page.locator("header [data-nav-cta]");
	const mango = "rgb(255, 178, 62)";
	await expect(cta).not.toHaveCSS("background-color", mango);
	await page.locator("#servicios").scrollIntoViewIfNeeded();
	await page.mouse.wheel(0, 900);
	await expect(cta).toHaveCSS("background-color", mango);
});
