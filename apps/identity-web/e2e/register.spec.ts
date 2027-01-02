import type { Page } from "@playwright/test";
import { type Engine, error, expect, heading, R, test } from "./engine";

const LOGIN = { body: { action: "login", login_hint: null } };
const next = (page: Page) => page.getByRole("button", { name: "Siguiente" }).click();

async function start(page: Page, engine: Engine) {
	engine.on(`POST ${R}/resolve`, { body: { action: "self_registration" } }).on("GET /accounts/terms", { body: { terms: { version: "1", url: "https://yimall.co/legal/terms" }, data_policy: { version: "1", url: null } } });
	await page.goto("/signin/requests/r1");
}
async function fill(page: Page) {
	await page.getByLabel("Correo").fill("ana@example.com");
	await next(page);
	await page.getByLabel("Nombre").fill("Ana María");
	await page.getByLabel("Apellidos").fill("Restrepo");
	await next(page);
	await page.getByLabel("Mes").selectOption("marzo");
	await page.getByLabel("Año").selectOption("1994");
	await page.getByLabel("Día").selectOption("14");
	await next(page);
	await page.getByLabel("Contraseña", { exact: true }).fill("Camion#26");
	await next(page);
}

test.describe("US-007", () => {
	test("@FR-030 to @FR-033 @FR-068 five steps, the code and back to sign in", async ({ page, engine }) => {
		engine.on("POST /accounts/register", { status: 202, body: { status: "verification_required" } }).on("POST /accounts/verify-email", error(400, "invalid_code"), {}).on("POST /accounts/resend-code", { status: 202 }).on(`POST ${R}/registration-return`, LOGIN);
		await start(page, engine);
		await expect(page.getByText("Paso 1 de 5")).toBeVisible();
		await fill(page);
		await expect(page.getByText("Paso 5 de 5")).toBeVisible();
		await expect(page.getByText("14 de marzo de 1994")).toBeVisible();
		await expect(page.getByRole("link", { name: "términos" })).toHaveAttribute("href", "https://yimall.co/legal/terms");
		await expect(page.getByRole("link", { name: "política de datos" })).toHaveCount(0);
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await expect(page.getByText("Acéptalos para crear la cuenta.")).toBeVisible();
		expect(engine.sent("POST /accounts/register")).toEqual([]);
		await page.getByLabel(/Acepto los/).check();
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await expect(page.getByText("Enviamos un código a ana@example.com.")).toBeVisible();
		expect(engine.sent("POST /accounts/register")).toEqual([{ email: "ana@example.com", given_name: "Ana María", family_name: "Restrepo", birth_date: "1994-03-14", password: "Camion#26", alias: null, phone: null, accept_terms: true }]);
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("000000");
		await page.keyboard.press("Enter");
		await expect(page.getByText("El código no es válido o venció.")).toBeVisible();
		await page.getByRole("button", { name: "Enviar otro código" }).click();
		await expect(page.getByText("recibirás otro código")).toBeVisible();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
		await page.keyboard.press("Enter");
		await expect(heading(page, "Inicia sesión")).toBeVisible();
		// @FR-061: these routes have no session, and no CSRF token.
		const open = engine.calls.filter(({ key }) => key.startsWith("POST /accounts/"));
		expect(open.length).toBe(4);
		for (const { headers } of open) expect(headers).not.toHaveProperty("x-csrf-token");
	});

	test("@FR-069 going back keeps every answer", async ({ page, engine }) => {
		await start(page, engine);
		await fill(page);
		await page.getByRole("button", { name: "Editar: Nombre" }).click();
		await expect(page.getByLabel("Nombre")).toHaveValue("Ana María");
		await page.getByRole("button", { name: "Atrás" }).click();
		await expect(page.getByLabel("Correo")).toHaveValue("ana@example.com");
		await next(page);
		await next(page);
		await expect(page.getByLabel("Día")).toHaveValue("14");
		await next(page);
		await expect(page.getByLabel("Contraseña", { exact: true })).toHaveValue("Camion#26");
	});

	test("@FR-070 a date without free text, that exists and of an adult", async ({ page, engine }) => {
		await start(page, engine);
		await page.getByLabel("Correo").fill("ana@example.com");
		await next(page);
		await page.getByLabel("Nombre").fill("Ana");
		await page.getByLabel("Apellidos").fill("Gil");
		await next(page);
		await expect(page.locator("fieldset input")).toHaveCount(0);
		await next(page);
		await expect(page.getByText("Elige el día, el mes y el año.")).toHaveCount(1);
		await page.getByLabel("Día").selectOption("31");
		await expect(page.getByText("Elige el día, el mes y el año.")).toHaveCount(0);
		await page.getByLabel("Mes").selectOption("febrero");
		await expect(page.getByLabel("Día")).toHaveValue("29");
		await page.getByLabel("Año").selectOption("1995");
		await expect(page.getByLabel("Día")).toHaveValue("28");
		await expect(page.getByLabel("Día").locator("option:not([hidden])")).toHaveCount(28);
		const eighteen = new Date().getFullYear() - 18;
		await page.getByLabel("Año").selectOption(String(eighteen));
		await page.getByLabel("Mes").selectOption("diciembre");
		await page.getByLabel("Día").selectOption("31");
		if (new Date() < new Date(new Date().getFullYear(), 11, 31)) {
			await next(page);
			await expect(page.getByRole("alert").getByText("Debes tener 18 años cumplidos.")).toBeVisible();
		}
	});

	test("@FR-071 @FR-007 a rejected field takes the person to its step", async ({ page, engine }) => {
		engine.on("POST /accounts/register", error(422, "invalid_request", { fields: [{ field: "alias", rule: "taken" }] }), error(422, "invalid_request", { fields: [{ field: "password", rule: "leaked" }] }));
		await start(page, engine);
		await fill(page);
		await page.getByRole("button", { name: "Agregar alias o teléfono" }).click();
		await page.getByLabel("Alias (opcional)").fill("ana.r");
		await page.getByLabel(/Acepto los/).check();
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await expect(page.getByText("Ya está en uso. Elige otro.")).toBeVisible();
		await expect(page.getByLabel("Alias (opcional)")).toBeFocused();
		await page.getByLabel("Alias (opcional)").fill("ana.rr");
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await expect(page.getByText("Paso 4 de 5")).toBeVisible();
		await expect(page.getByText("aparece en filtraciones conocidas")).toBeVisible();
		await page.getByLabel("Contraseña", { exact: true }).fill("Camion#27");
		await next(page);
		await expect(page.getByLabel("Alias (opcional)")).toHaveValue("ana.rr");
	});

	test("@FR-034 @FR-035 without a live request", async ({ page, engine }) => {
		engine.on("POST /accounts/register", { status: 202 }).on("POST /accounts/verify-email", {}).on(`POST ${R}/registration-return`, error(404, "not_found"));
		await start(page, engine);
		await fill(page);
		await page.getByLabel(/Acepto los/).check();
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
		await page.keyboard.press("Enter");
		await expect(heading(page, "Tu cuenta está lista")).toBeVisible();
	});
});

test("US-007 @FR-005 a step that cannot be downloaded is told, and can be asked again", async ({ page, engine }) => {
	await start(page, engine);
	await heading(page, "¿Cuál es tu correo?").waitFor();
	await page.route(/assets\/register-/, (route) => route.abort());
	await page.reload();
	await expect(heading(page, "No pudimos conectar")).toBeVisible();
	await page.unroute(/assets\/register-/);
	await page.getByRole("button", { name: "Reintentar" }).click();
	await expect(heading(page, "¿Cuál es tu correo?")).toBeVisible();
});
