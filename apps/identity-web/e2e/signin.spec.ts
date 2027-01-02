import { back, error, expect, heading, R, test } from "./engine";

const LOGIN = { body: { action: "login", login_hint: null } };

test.describe("US-002", () => {
	test("@FR-011 @FR-002 one subject per step, and back to the application", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, back());
		await page.goto("/signin/requests/r1");
		await expect(heading(page, "Inicia sesión")).toBeVisible();
		await expect(page.getByLabel("Contraseña", { exact: true })).not.toBeInViewport({ ratio: 0.5 });
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		await expect(heading(page, "Escribe tu contraseña")).toBeVisible();
		await expect(page.getByLabel("Contraseña", { exact: true })).toBeFocused();
		await expect(page.getByText("ana@example.com")).toBeVisible();
		// @FR-067: until here, nothing about the e-mail was sent.
		expect(engine.calls.map(({ key }) => key)).toEqual(["GET /authn/csrf", `POST ${R}/resolve`]);
		await page.getByLabel("Recordarme").check();
		await page.getByLabel("Contraseña", { exact: true }).fill("Camion#26");
		await page.getByRole("button", { name: "Entrar" }).click();
		await expect(page).toHaveURL(/\/authorize\/resume\/r1$/);
		expect(engine.sent(`POST ${R}/login`)).toEqual([{ identifier: "ana@example.com", password: "Camion#26", remember: true }]);
		expect(engine.calls.at(-1)?.headers["x-csrf-token"]).toBe("csrf-1");
	});

	test("@FR-066 a password manager that fills both skips a step", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, back());
		await page.goto("/signin/requests/r1");
		await heading(page, "Inicia sesión").waitFor();
		await page.evaluate(() => {
			const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
			for (const [name, value] of [["email", "ana@example.com"], ["password", "Camion#26"]] as const) {
				const input = document.querySelector<HTMLInputElement>(`input[name=${name}]`)!;
				set.call(input, value);
				input.dispatchEvent(new Event("input", { bubbles: true }));
			}
		});
		await page.getByRole("button", { name: "Continuar" }).click();
		await expect(page).toHaveURL(/resume/);
		expect(engine.sent(`POST ${R}/login`)).toHaveLength(1);
	});

	test("@FR-012 @FR-013 the hint, a rejected e-mail and wrong credentials", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, { body: { action: "login", login_hint: "ana@example.com" } }).on(`POST ${R}/login`, error(401, "invalid_credentials"));
		await page.goto("/signin/requests/r1");
		const email = page.getByLabel("Correo");
		await expect(email).toHaveValue("ana@example.com");
		await email.fill("ana");
		await page.getByRole("button", { name: "Continuar" }).click();
		await expect(page.getByText("Escribe un correo como")).toBeVisible();
		await expect(email).toBeFocused();
		await email.fill("ana@example.com");
		await expect(page.getByText("Escribe un correo como")).toBeHidden();
		await page.getByRole("button", { name: "Continuar" }).click();
		const password = page.getByLabel("Contraseña", { exact: true });
		await password.fill("mala");
		await page.getByRole("button", { name: "Entrar" }).click();
		await expect(page.getByText("Credenciales incorrectas.")).toBeVisible();
		await expect(password).toHaveValue("");
		await expect(password).toBeFocused();
		await page.getByRole("button", { name: "Cambiar" }).click();
		await expect(email).toHaveValue("ana@example.com");
	});

	test("@FR-014 @FR-017 @FR-018 disabled account, show the password and cancel", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, error(403, "account_disabled")).on(`POST ${R}/cancel`, back());
		await page.goto("/signin/requests/r1");
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		const password = page.getByLabel("Contraseña", { exact: true });
		await password.fill("Camion#26");
		await page.getByRole("button", { name: "Mostrar la contraseña" }).click();
		await expect(password).toHaveAttribute("type", "text");
		await page.getByRole("button", { name: "Entrar" }).click();
		await expect(page.getByText("Esta cuenta está desactivada.")).toBeVisible();
		await page.getByRole("button", { name: "Atrás" }).click();
		await page.getByRole("button", { name: "Cancelar" }).click();
		await expect(page).toHaveURL(/resume/);
	});
});

test.describe("US-001", () => {
	test("@FR-003 never leaves this origin", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, { body: { action: "return_to_authorization", location: "https://otro.example/x" } });
		await page.goto("/signin/requests/r1");
		await expect(heading(page, "No se puede continuar")).toBeVisible();
		expect(page.url()).toContain("/signin/requests/r1");
	});

	test("@FR-004 @FR-010 an expired request", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, error(404, "not_found", { correlation_id: "c0ffee01" }));
		await page.goto("/signin/requests/r1");
		await expect(heading(page, "No se puede continuar")).toBeVisible();
		await expect(page.getByText("c0ffee01")).toBeVisible();
	});

	test("@FR-005 @FR-062 an outage and a lost token can be tried again", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, error(503, "temporarily_unavailable"), LOGIN).on(`POST ${R}/login`, error(403, "csrf_invalid"), back()).on("GET /authn/csrf", { body: { csrf_token: "a" } }, { body: { csrf_token: "b" } }, { body: { csrf_token: "c" } });
		await page.goto("/signin/requests/r1");
		await page.getByRole("button", { name: "Reintentar" }).click();
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		await page.getByLabel("Contraseña", { exact: true }).fill("Camion#26");
		await page.getByRole("button", { name: "Entrar" }).click();
		await expect(page.getByText("Vuelve a intentarlo.")).toBeVisible();
		await page.getByRole("button", { name: "Entrar" }).click();
		await expect(page).toHaveURL(/resume/);
		expect(engine.calls.at(-1)?.headers["x-csrf-token"]).toBe("c");
	});

	test("@FR-006 @FR-008 one send, and the time left of a block", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, async () => {
			await new Promise((r) => setTimeout(r, 300));
			return { ...error(429, "too_many_attempts", { retry_after_secs: 2 }), headers: { "retry-after": "300" } };
		});
		await page.goto("/signin/requests/r1");
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		await page.getByLabel("Contraseña", { exact: true }).fill("x");
		await page.keyboard.press("Enter");
		await page.keyboard.press("Enter");
		await expect(page.getByText(/Podrás volver a intentarlo en 0:0[12]/)).toBeVisible();
		await expect(page.getByRole("button", { name: "Entrar" })).toBeDisabled();
		expect(engine.sent(`POST ${R}/login`)).toHaveLength(1);
		await expect(page.getByRole("button", { name: "Entrar" })).toBeEnabled();
	});
});

test.describe("US-003", () => {
	test("@FR-015 choose an open account, or another", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, { body: { action: "select_account", accounts: [{ sub: "s1", email: "ana@example.com" }, { sub: "s2", email: "equipo@example.com" }] } }).on(`POST ${R}/account`, LOGIN);
		await page.goto("/signin/requests/r1");
		await expect(page.getByRole("button", { name: "ana@example.com" })).toBeVisible();
		await page.getByRole("button", { name: "Usar otra cuenta" }).click();
		await expect(heading(page, "Inicia sesión")).toBeVisible();
		expect(engine.sent(`POST ${R}/account`)).toEqual([{ other: true }]);
	});

	test("@FR-016 the limit of accounts", async ({ page, engine }) => {
		engine.on(`POST ${R}/resolve`, LOGIN).on(`POST ${R}/login`, error(409, "session_limit_reached", { sessions: [{ sid: "a1", email: "uno@example.com" }, { sid: "a2", email: null }] }), back());
		await page.goto("/signin/requests/r1");
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		await page.getByLabel("Contraseña", { exact: true }).fill("Camion#26");
		await page.keyboard.press("Enter");
		await page.getByRole("button", { name: "Cerrar la sesión de uno@example.com" }).click();
		await expect(page).toHaveURL(/resume/);
		expect(engine.sent(`POST ${R}/login`)[1]).toMatchObject({ close_session: "a1", password: "Camion#26" });
	});
});

test.describe("US-004 and US-005", () => {
	test("@FR-019 @FR-020 @FR-021 only the enrolled factors, and the limit of codes", async ({ page, engine }) => {
		engine
			.on(`POST ${R}/resolve`, { body: { action: "second_factor" } })
			.on(`GET ${R}/second-factor`, { body: { factors: ["email"], backup_code: true } })
			.on(`POST ${R}/second-factor/email-code`, { body: { expires_at: 1_798_840_000 } }, error(429, "too_many_codes", { retry_after_secs: 600 }))
			.on(`POST ${R}/second-factor`, error(401, "invalid_code"), back());
		await page.goto("/signin/requests/r1");
		await expect(page.getByRole("button", { name: "Usar mi app de códigos" })).toHaveCount(0);
		await page.getByRole("button", { name: "Enviar código" }).click();
		await expect(page.getByText(/Vale hasta las/)).toBeVisible();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("000000");
		await page.keyboard.press("Enter");
		await expect(page.getByText("El código no es válido o venció.")).toBeVisible();
		await page.getByRole("button", { name: "Enviar otro código" }).click();
		await expect(page.getByText(/Ya enviamos 3 códigos\. Podrás volver a intentarlo en (10:00|9:5\d)/)).toBeVisible();
		await page.getByRole("button", { name: "Usar un código de respaldo" }).click();
		await page.getByLabel("Código de respaldo").fill("abcd-efgh");
		await page.keyboard.press("Enter");
		await expect(page).toHaveURL(/resume/);
		expect(engine.sent(`POST ${R}/second-factor`)[1]).toEqual({ factor: "backup_code", code: "abcd-efgh" });
	});

	test("@FR-022 to @FR-025 enrolls an app and keeps the backup codes", async ({ page, engine, context }) => {
		await context.grantPermissions(["clipboard-read", "clipboard-write"]);
		const codes = Array.from({ length: 10 }, (_, i) => `respaldo-${i}`);
		engine
			.on(`POST ${R}/resolve`, LOGIN)
			.on(`POST ${R}/login`, { body: { action: "factor_enrollment" } })
			.on(`POST ${R}/enrollment/totp`, { body: { secret: "JBSWY3DPEHPK3PXP", provisioning_uri: "otpauth://x", qr: { side: 29, path: "M4 4h1v1h-1z" } } })
			.on(`POST ${R}/enrollment`, { body: { action: "return_to_authorization", location: "/authorize/resume/r1", backup_codes: codes } });
		await page.goto("/signin/requests/r1");
		await page.getByLabel("Correo").fill("ana@example.com");
		await page.keyboard.press("Enter");
		await page.getByLabel("Contraseña", { exact: true }).fill("Camion#26");
		await page.keyboard.press("Enter");
		await page.getByRole("button", { name: "Con una app de códigos" }).click();
		await expect(page.getByRole("img", { name: "Código QR" })).toBeVisible();
		await expect(page.getByText("JBSW Y3DP EHPK 3PXP")).toBeVisible();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
		await page.keyboard.press("Enter");
		await expect(page.getByText("respaldo-9")).toBeVisible();
		await expect(page.getByRole("button", { name: "Continuar" })).toBeDisabled();
		await page.getByRole("button", { name: "Copiar los códigos" }).click();
		await expect(page.getByText("Copiados")).toBeVisible();
		await page.getByLabel("Ya los guardé").check();
		await page.getByRole("button", { name: "Continuar" }).click();
		await expect(page).toHaveURL(/resume/);
	});
});

test("US-004 @FR-077 the code takes six digits, one per box, and nothing else", async ({ page, engine }) => {
	engine.on(`POST ${R}/resolve`, { body: { action: "second_factor" } }).on(`GET ${R}/second-factor`, { body: { factors: ["totp"], backup_code: false } }).on(`POST ${R}/second-factor`, error(401, "invalid_code"), back());
	await page.goto("/signin/requests/r1");
	const boxes = page.locator("[data-digit]");
	await expect(boxes).toHaveCount(6);
	const typed = async () => (await boxes.evaluateAll((all) => all.map((e) => (e as HTMLInputElement).value))).join("|");
	await boxes.first().click();
	await page.keyboard.type("4a9-2 0x39871");
	// Past the sixth digit the last box is written again.
	expect(await typed()).toMatch(/^4\|9\|2\|0\|3\|\d$/);
	await page.keyboard.press("Backspace");
	expect(await typed()).toBe("4|9|2|0|3|");
	await page.getByRole("button", { name: "Confirmar" }).click();
	await expect(page.getByText("Escribe los 6 dígitos.")).toBeVisible();
	expect(engine.sent(`POST ${R}/second-factor`)).toEqual([]);
	await expect(boxes.nth(5)).toBeFocused();
	// Pasted as some e-mails show it.
	await boxes.first().evaluate((e) => {
		const data = new DataTransfer();
		data.setData("text/plain", "492 039");
		(e as HTMLInputElement).focus();
		e.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
	});
	expect(await typed()).toBe("4|9|2|0|3|9");
	await page.keyboard.press("Enter");
	await expect(page.getByText("El código no es válido o venció.")).toBeVisible();
	expect(await typed()).toBe("|||||");
	await expect(boxes.first()).toBeFocused();
	await page.keyboard.type("111111");
	await page.keyboard.press("Enter");
	await expect(page).toHaveURL(/resume/);
	expect(engine.sent(`POST ${R}/second-factor`)).toEqual([{ factor: "totp", code: "492039" }, { factor: "totp", code: "111111" }]);
});
