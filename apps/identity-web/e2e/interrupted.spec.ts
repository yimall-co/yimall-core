import type { Page } from "@playwright/test";
import { back, type Engine, error, expect, heading, R, test } from "./engine";

// What happens when something goes wrong in the middle of a flow.

const LOGIN = { body: { action: "login", login_hint: null } };
const GONE = error(404, "not_found");
const password = (page: Page) => page.getByLabel("Contraseña", { exact: true });
async function enter(page: Page, email = "ana@example.com", secret = "Camion#26") {
	await page.getByLabel("Correo").fill(email);
	await page.keyboard.press("Enter");
	await password(page).fill(secret);
	await page.keyboard.press("Enter");
}

test.describe("@FR-004 the request expires in the middle", () => {
	const ended = async (page: Page) => {
		await expect(heading(page, "No se puede continuar")).toBeVisible();
		await expect(heading(page, "No se puede continuar")).toBeFocused();
	};
	test("at the password", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, GONE);
		await page.goto("/signin/requests/r1");
		await enter(page);
		await ended(page);
	});
	for (const [button, step] of [["Crear cuenta", "self-registration"], ["Cancelar", "cancel"]] as const) {
		test(`at «${button}»`, async ({ page, engine }) => {
			engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/${step}`, GONE);
			await page.goto("/signin/requests/r1");
			await page.getByRole("button", { name: button }).click();
			await ended(page);
		});
	}
	test("at the second factor, which is not an expired attempt", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, { body: { action: "second_factor" } }).on(`GET ${R}/second-factor`, { body: { factors: ["totp"] } }).on(`POST ${R}/second-factor`, error(401, "login_expired"), GONE);
		await page.goto("/signin/requests/r1");
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("123456");
		await page.keyboard.press("Enter");
		await expect(page.getByText("Pasó demasiado tiempo.")).toBeVisible();
		expect(engine.sent(`POST ${R}/second-factor`)).toEqual([{ factor: "totp", code: "123456" }]);
		await page.goto("/signin/requests/r1");
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("123456");
		await page.keyboard.press("Enter");
		await ended(page);
	});
});

test("@FR-020 @FR-021 asking for too many codes keeps the field of the last one", async ({ page, engine }) => {
	engine
		.on(`POST ${R}/resolve`, { body: { action: "second_factor" } })
		.on(`GET ${R}/second-factor`, { body: { factors: ["email"] } })
		.on(`POST ${R}/second-factor/email-code`, { body: { expires_at: 1_798_840_000 } }, error(429, "too_many_codes", { retry_after_secs: 600 }))
		.on(`POST ${R}/second-factor`, back());
	await page.goto("/signin/requests/r1");
	await page.getByRole("button", { name: "Enviar código" }).click();
	await page.getByRole("button", { name: "Enviar otro código" }).click();
	await expect(page.getByText(/Ya enviamos 3 códigos/)).toBeVisible();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
	await page.getByRole("button", { name: "Confirmar" }).click();
	await expect(page).toHaveURL(/resume/);
});

test("@FR-019 the factors of one account are not offered to another", async ({ page, engine }) => {
	engine
		.on(`POST ${R}/resolve`, LOGIN)
		.on(`POST ${R}/login`, { body: { action: "second_factor" } })
		.on(`GET ${R}/second-factor`, { body: { factors: ["totp"] } }, { body: { factors: ["email"] } })
		.on(`POST ${R}/second-factor`, error(401, "login_expired"));
	await page.goto("/signin/requests/r1");
	await enter(page);
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("123456");
	await page.keyboard.press("Enter");
	await expect(heading(page, "Inicia sesión")).toBeVisible();
	await enter(page, "luis@example.com");
	await expect(page.getByRole("button", { name: "Enviar código" })).toBeVisible();
});

test("@FR-008 a block while reading the factors says how long it lasts", async ({ page, engine }) => {
	engine.on(`POST ${R}/resolve`, { body: { action: "second_factor" } }).on(`GET ${R}/second-factor`, { ...error(429, "too_many_requests"), headers: { "retry-after": "3600" } });
	await page.goto("/signin/requests/r1");
	await expect(page.getByText(/Podrás volver a intentarlo en (60:00|59:5\d)/)).toBeVisible();
	await expect(page.getByRole("button", { name: "Reintentar" })).toBeDisabled();
});

test("@FR-013 a password is never sent with another e-mail", async ({ page, engine }) => {
	engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, back());
	await page.goto("/signin/requests/r1");
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
	await password(page).fill("DeAna#26");
	await page.getByRole("button", { name: "Cambiar" }).click();
	await page.getByLabel("Correo").fill("luis@example.com");
	await page.keyboard.press("Enter");
	await expect(heading(page, "Escribe tu contraseña")).toBeVisible();
	await expect(password(page)).toHaveValue("");
	expect(engine.sent(`POST ${R}/login`)).toEqual([]);
});

async function register(page: Page, engine: Engine) {
	engine.on(`POST ${R}/resolve`, { body: { action: "self_registration" } });
	await page.goto("/signin/requests/r1");
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
	await page.getByLabel("Nombre").fill("Ana");
	await page.getByLabel("Apellidos").fill("Gil");
	await page.keyboard.press("Enter");
	await page.getByLabel("Día").selectOption("14");
	await page.getByLabel("Mes").selectOption("marzo");
	await page.getByLabel("Año").selectOption("1994");
	await page.getByRole("button", { name: "Siguiente" }).click();
	await password(page).fill("Camion#26");
	await page.keyboard.press("Enter");
}

test("@FR-033 a verified account is not asked for its code again", async ({ page, engine }) => {
	engine.on("GET /accounts/terms", { body: {} }).on("POST /accounts/register", { status: 202 }).on("POST /accounts/verify-email", {}, error(400, "invalid_code")).on(`POST ${R}/registration-return`, error(503, "temporarily_unavailable"), LOGIN);
	await register(page, engine);
	await page.getByLabel(/Acepto los/).check();
	await page.getByRole("button", { name: "Crear cuenta" }).click();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
	await page.keyboard.press("Enter");
	await expect(page.getByText("No pudimos conectar con Yimall.")).toBeVisible();
	await page.getByRole("button", { name: "Continuar" }).click();
	await expect(heading(page, "Inicia sesión")).toBeVisible();
	expect(engine.sent("POST /accounts/verify-email")).toHaveLength(1);
});

test("@FR-031 nobody accepts terms that could not be read", async ({ page, engine }) => {
	engine.on("GET /accounts/terms", error(503, "temporarily_unavailable"), { body: { terms: { url: "https://yimall.co/t" }, data_policy: { url: "https://yimall.co/p" } } });
	await register(page, engine);
	await expect(page.getByRole("button", { name: "Crear cuenta" })).toBeDisabled();
	await page.getByRole("button", { name: "Cargar los términos" }).click();
	await expect(page.getByRole("link", { name: "política de datos" })).toBeVisible();
	await expect(page.getByRole("button", { name: "Crear cuenta" })).toBeEnabled();
});

test("@FR-028 the rules that the engine refuses are named", async ({ page, engine }) => {
	engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/recovery`, {}, error(503, "temporarily_unavailable")).on(`POST ${R}/recovery/code`, { body: { action: "new_password" } }).on(`POST ${R}/recovery/password`, error(422, "password_policy", { rules: ["missing_symbol"] }));
	await page.goto("/signin/requests/r1");
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
	await page.getByRole("button", { name: "¿La olvidaste?" }).click();
	await page.getByRole("button", { name: "Enviar código" }).click();
	// @FR-005: a resend that failed is told.
	await page.getByRole("button", { name: "Enviar otro código" }).click();
	await expect(page.getByText("No pudimos conectar con Yimall.")).toBeVisible();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("111111");
	await page.keyboard.press("Enter");
	await page.getByLabel("Contraseña nueva").fill("Camion#26");
	await page.keyboard.press("Enter");
	await expect(page.getByText("Le falta: un símbolo.")).toBeVisible();
});

test.describe("«Mi cuenta»", () => {
	const own = { csrf_token: "a1", email: "ana@example.com", pending_email: null as string | null, given_name: "Ana", family_name: "Gil", birth_date: "1994-03-14", alias: null, phone: null, is_administrator: false, applications: { items: [], has_more: false } };

	test("@FR-062 another session in another tab only needs a second try", async ({ page, engine }) => {
		engine.on("GET /accounts/me", { body: own }, { body: { ...own, csrf_token: "a2" } }).on("PUT /accounts/me/profile", error(403, "csrf_invalid"), { status: 204 });
		await page.goto("/account");
		await page.getByRole("button", { name: "Editar mis datos" }).click();
		await page.getByLabel("Alias (opcional)").fill("ana.r");
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Vuelve a intentarlo.")).toBeVisible();
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Guardamos tus datos.")).toBeVisible();
		const sent = engine.calls.filter(({ key }) => key.startsWith("PUT"));
		expect(sent.map(({ headers }) => headers["x-csrf-token"])).toEqual(["a1", "a2"]);
		expect(sent[1]?.body).toMatchObject({ alias: "ana.r" });
	});

	test("@FR-048 @FR-058 an unfinished change of e-mail can be resumed", async ({ page, engine }) => {
		engine.on("GET /accounts/me", { body: own }, { body: { ...own, pending_email: "ana.r@example.com" } }).on("GET /accounts/me/sensitive", { body: { deletion_due_at: "2027-01-31T12:00:00Z" } }).on("POST /accounts/me/email", { status: 202 });
		await page.goto("/account/email");
		await page.getByLabel("Correo nuevo").fill("ana.r@example.com");
		await page.getByRole("button", { name: "Enviar código" }).click();
		await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
		await page.getByRole("button", { name: "Cancelar" }).click();
		await expect(page.getByText("Falta confirmar ana.r@example.com")).toBeVisible();
		await page.getByRole("link", { name: /Continuar/ }).click();
		await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeVisible();
	});
});
