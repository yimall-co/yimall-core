import { devices, expect, type Page, test } from "@playwright/test";
import { collectErrors, ownAddress, skipIntro } from "./helpers";

test.beforeEach(async ({ page }) => {
	await skipIntro(page);
	await ownAddress(page);
});

const next = (page: Page) => page.getByRole("button", { name: "Siguiente" });

const ready = (page: Page) => expect(page.locator("form[data-ready]")).toBeAttached();

async function fillToReview(page: Page) {
	await ready(page);
	await page.locator('input[value="software"]').check();
	await next(page).click();
	await page.locator("#contact-name").fill("Ana");
	await page.locator("#contact-name").press("Enter");
	await page.locator("#contact-message").fill("Queremos lanzar una aplicación para agendar citas.");
	await next(page).click();
	await page.locator("#contact-email").fill("ana@ejemplo.com");
	await page.locator("#contact-email").press("Enter");
}

const send = async (page: Page) => {
	await page.locator('input[name="consent"]').check();
	// Under three seconds the submission counts as automated (BR-013).
	await page.waitForTimeout(3100);
	await page.locator("#contacto button[type=submit]").click();
};

test("asks one question per step and keeps every answer (US-006)", async ({ page }) => {
	const errors = collectErrors(page);
	await page.goto("/#contacto");
	await ready(page);
	await expect(page.getByText("Paso 1 de 5")).toBeVisible();
	await expect(page.locator("#contact-name")).toBeHidden();

	await next(page).click();
	await expect(page.getByText("Elige una opción para seguir.")).toBeVisible();

	await page.locator('input[value="software"]').check();
	await next(page).click();
	await expect(page.locator("#contact-name")).toBeFocused();
	await page.locator("#contact-name").fill("Ana");
	await page.locator("#contact-name").press("Enter");

	await expect(page.getByText("Ana, ¿qué tienes en mente?")).toBeVisible();
	await expect(page.locator("#contact-message")).toBeFocused();
	await page.locator("#contact-message").fill("a".repeat(2012));
	await next(page).click();
	await expect(page.getByText("Te sobran 12 caracteres.")).toBeVisible();
	await expect(page.locator("#contact-message")).toHaveValue("a".repeat(2012));
	await page.locator("#contact-message").fill("Una app de citas.");
	await next(page).click();

	await page.locator("#contact-email").fill("ana@");
	await next(page).click();
	await expect(page.getByText("Escribe el correo completo")).toBeVisible();
	await expect(page.locator("#contact-email")).toHaveValue("ana@");
	await page.locator("#contact-email").fill("ana@ejemplo.com");
	await next(page).click();

	await expect(page.getByText("Todo encaja, Ana")).toBeVisible();
	await expect(page.locator('input[name="consent"]')).not.toBeChecked();
	await page.getByRole("button", { name: "Editar: Tu idea" }).click();
	await page.locator("#contact-message").fill("Otra idea.");
	await next(page).click();
	await expect(page.locator("#contact-email")).toHaveValue("ana@ejemplo.com");
	await next(page).click();

	await page.getByRole("button", { name: "Agregar empresa o teléfono" }).click();
	await page.locator("#contact-phone").fill("12345");
	await send(page);
	await expect(page.getByText("Revisa el teléfono")).toBeVisible();
	expect(errors).toEqual([]);
});

test("confirms once the provider accepts, sending a single time (FR-023, FR-025)", async ({ page }) => {
	const posts: string[] = [];
	page.on("request", (r) => r.method() === "POST" && !r.url().includes("/_vercel/") && posts.push(r.url()));
	await page.goto("/#contacto");
	await fillToReview(page);
	await page.locator('input[name="consent"]').check();
	await page.waitForTimeout(3100);
	await page.locator("#contacto button[type=submit]").dblclick();
	await expect(page.getByText("Recibimos tu proyecto, Ana")).toBeVisible();
	expect(posts).toHaveLength(1);
});

test("keeps what was written when delivery fails (FR-024)", async ({ page }) => {
	await page.goto("http://localhost:3101/#contacto");
	await fillToReview(page);
	await send(page);
	await expect(page.getByText("Tu mensaje no se envió.")).toBeVisible();
	await expect(page.locator("#contact-message")).toHaveValue("Queremos lanzar una aplicación para agendar citas.");
	await expect(page.locator('input[name="consent"]')).toBeChecked();
});

test("preselects the service of the page (FR-013)", async ({ page }) => {
	await page.goto("/servicios/marketing");
	await expect(page.locator('input[value="marketing"]')).toBeChecked();
});

test.describe("on a phone", () => {
	test.use({ userAgent: devices["Pixel 7"].userAgent, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

	test("opens the menu as a sheet that Escape closes (US-003)", async ({ page }) => {
		await page.goto("/");
		const sheet = page.getByRole("dialog");
		// The first tap can land before hydration on a loaded machine.
		await expect(async () => {
			await page.getByRole("button", { name: "Menú" }).first().click();
			await expect(sheet.getByRole("link", { name: "Cuéntanos tu proyecto" })).toBeVisible({ timeout: 1000 });
		}).toPass();
		await page.keyboard.press("Escape");
		await expect(sheet).toBeHidden();
	});

	test("completes the form by tapping", async ({ page }) => {
		await page.goto("/#contacto");
		await fillToReview(page);
		await send(page);
		await expect(page.getByText("Recibimos tu proyecto, Ana")).toBeVisible();
	});
});

test.describe("without JavaScript", () => {
	test.use({ javaScriptEnabled: false });

	test("offers every field in one form that still sends (FR-056)", async ({ page }) => {
		await page.goto("/");
		for (const id of ["contact-name", "contact-message", "contact-email", "contact-company", "contact-phone"])
			await expect(page.locator(`#${id}`)).toBeVisible();
		await page.locator('input[value="content"]').check();
		await page.locator("#contact-name").fill("Ana");
		await page.locator("#contact-message").fill("Un video de producto.");
		await page.locator("#contact-email").fill("ana@ejemplo.com");
		await page.locator('input[name="consent"]').check();
		await page.locator("#contacto button[type=submit]").click();
		await expect(page.getByText("Recibimos tu proyecto, Ana")).toBeVisible();
	});
});

test("keeps an answer typed before the page hydrates", async ({ page }) => {
	const errors = collectErrors(page);
	let release = () => {};
	const held = new Promise<void>((resolve) => (release = resolve));
	await page.route("**/_next/static/**/*.js", async (route) => {
		await held;
		await route.continue();
	});
	await page.goto("/#contacto", { waitUntil: "commit" });
	await page.locator('input[value="software"]').check();
	release();
	await ready(page);
	await next(page).click();
	await expect(page.locator("#contact-name")).toBeFocused();
	expect(errors).toEqual([]);
});
