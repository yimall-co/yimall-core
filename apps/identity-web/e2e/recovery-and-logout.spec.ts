import { back, error, expect, heading, R, test } from "./engine";

const LOGIN = { body: { action: "login", login_hint: null } };

test("US-006 @FR-026 @FR-027 @FR-028 recovers with a second factor", async ({ page, engine }) => {
	engine
		.on(`POST ${R}/resolve`, LOGIN)
		.on(`POST ${R}/recovery`, { body: { action: "recovery_code_requested" } })
		.on(`POST ${R}/recovery/code`, { body: { action: "second_factor" } })
		.on(`GET ${R}/recovery/second-factor`, { body: { factors: ["totp"], backup_code: false } })
		.on(`POST ${R}/recovery/second-factor`, { body: { action: "new_password" } })
		.on(`POST ${R}/recovery/password`, error(422, "password_leaked"), back());
	await page.goto("/signin/requests/r1");
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
	await page.getByRole("button", { name: "¿La olvidaste?" }).click();
	await expect(page.getByLabel("Correo")).toHaveValue("ana@example.com");
	await page.getByRole("button", { name: "Enviar código" }).click();
	await expect(page.getByText("Si ana@example.com tiene una cuenta activa")).toBeVisible();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("111111");
	await page.keyboard.press("Enter");
	await expect(heading(page, "Confirma que eres tú")).toBeVisible();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("222222");
	await page.keyboard.press("Enter");
	const password = page.getByLabel("Contraseña nueva");
	await password.fill("corta");
	await page.keyboard.press("Enter");
	await expect(page.getByText("Todavía no cumple todas las reglas.")).toBeVisible();
	await password.fill("Camion#26");
	await expect(page.getByText(": cumplida")).toHaveCount(5);
	await page.keyboard.press("Enter");
	await expect(page.getByText("aparece en filtraciones conocidas")).toBeVisible();
	await password.fill("Camion#27");
	await page.keyboard.press("Enter");
	await expect(page).toHaveURL(/resume/);
});

test("US-006 @FR-029 the request expired meanwhile", async ({ page, engine }) => {
	engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/recovery`, {}).on(`POST ${R}/recovery/code`, { body: { action: "new_password" } }).on(`POST ${R}/recovery/password`, { body: { action: "password_changed" } });
	await page.goto("/signin/requests/r1");
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
	await page.getByRole("button", { name: "¿La olvidaste?" }).click();
	await page.getByRole("button", { name: "Enviar código" }).click();
	await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("111111");
	await page.keyboard.press("Enter");
	await page.getByLabel("Contraseña nueva").fill("Camion#26");
	await page.keyboard.press("Enter");
	await expect(heading(page, "Tu contraseña cambió")).toBeVisible();
});

test.describe("US-008", () => {
	const session = { sid: "a1", email: "ana@example.com" };

	test("@FR-036 confirms, and goes back to the application", async ({ page, engine }) => {
		engine.on("POST /authn/logout/resolve", { body: { action: "confirm_logout", session } }).on("POST /authn/logout/confirm", back("out"));
		await page.goto("/signin/logout?request=q1");
		await expect(page.getByText("Cuenta: ana@example.com")).toBeVisible();
		await page.getByRole("button", { name: "Cerrar sesión" }).click();
		await expect(page).toHaveURL(/resume\/out/);
		expect(engine.sent("POST /authn/logout/confirm")).toEqual([{ sid: "a1", request: "q1" }]);
	});

	test("@FR-036 @FR-037 @FR-038 several sessions, keep or close", async ({ page, engine }) => {
		engine
			.on("POST /authn/logout/resolve", { body: { action: "select_session", sessions: [session, { sid: "a2", email: "equipo@example.com" }] } })
			.on("POST /authn/logout/reject", { body: { action: "logout_rejected" } })
			.on("POST /authn/logout/confirm", { body: { action: "logged_out" } });
		await page.goto("/signin/logout");
		await page.getByRole("button", { name: "No cerrar" }).click();
		await expect(heading(page, "Tu sesión sigue abierta")).toBeVisible();
		await page.goto("/signin/logout");
		await page.getByRole("button", { name: "Cerrar la sesión de equipo@example.com" }).click();
		await expect(heading(page, "Cerraste la sesión")).toBeVisible();
		expect(engine.sent("POST /authn/logout/confirm")).toEqual([{ sid: "a2" }]);
	});

	test("@FR-038 @FR-074 tells that the session is closed when there is nowhere to go back to", async ({ page }) => {
		await page.goto("/signin/signed-out");
		await expect(heading(page, "Cerraste la sesión")).toBeVisible();
		await expect(page.getByText("Ya puedes cerrar esta página.")).toBeVisible();
	});
});
