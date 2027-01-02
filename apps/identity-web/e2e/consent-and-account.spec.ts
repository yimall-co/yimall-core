import { error, expect, heading, test } from "./engine";

const C = "/consent/interactions/r1";
const asked = { body: { action: "consent", csrf_token: "c1", shown_to: "s1", client: { name: "Rutas", logo_uri: "https://rutas.example/logo.png", client_uri: null, policy_uri: "https://rutas.example/p", tos_uri: null }, permissions: ["acceso a tu correo electrónico", "acceso cuando no estás presente"] } };
const gone = { body: { action: "return_to_authorization", location: "/authorize/consent/r1" } };

test.describe("US-009", () => {
	for (const [button, decision] of [["Permitir", "accept"], ["Cancelar", "reject"]] as const) {
		test(`@FR-039 to @FR-042 ${button}`, async ({ page, engine }) => {
			let logo = 0;
			await page.route("https://rutas.example/logo.png", (route) => {
				logo++;
				return route.fulfill({ contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>' });
			});
			engine.on(`GET ${C}`, asked).on(`POST ${C}`, gone);
			await page.goto("/consent/requests/r1");
			await expect(heading(page, "Rutas quiere acceder a tu cuenta")).toBeVisible();
			await expect(page.getByRole("listitem")).toHaveCount(2);
			await expect(page.getByRole("img", { name: "Logo de Rutas" })).toBeVisible();
			expect(logo).toBe(1);
			await page.getByRole("button", { name: button }).click();
			await expect(page).toHaveURL(/authorize\/consent\/r1/);
			expect(engine.sent(`POST ${C}`)).toEqual([{ decision, shown_to: "s1" }]);
			expect(engine.calls.at(-1)?.headers["x-csrf-token"]).toBe("c1");
		});
	}

	test("@FR-043 the same screen whatever the cause", async ({ page, engine }) => {
		await page.route("https://rutas.example/logo.png", (route) => route.abort());
		engine.on(`GET ${C}`, asked).on(`POST ${C}`, error(404, "not_found", { correlation_id: "beef" }));
		await page.goto("/consent/requests/r1");
		await page.getByRole("button", { name: "Permitir" }).click();
		await expect(heading(page, "No se puede continuar")).toBeVisible();
		await expect(page.getByText("beef")).toBeVisible();
	});
});

const own = { csrf_token: "a1", email: "ana@example.com", pending_email: null, given_name: "Ana María", family_name: "Restrepo", birth_date: "1994-03-14", alias: "ana.r", phone: null, is_administrator: false, applications: { items: [{ client_id: "rutas", name: "Rutas", since: "2027-01-01T12:00:00Z", permissions: ["acceso a tu correo electrónico"] }], has_more: false } };
const me = { body: own };
const ready = { body: { deletion_due_at: "2027-01-31T12:00:00Z" } };

test.describe("US-010 to US-013", () => {
	test("@FR-044 without a session it signs in and comes back", async ({ page, engine }) => {
		engine.on("GET /accounts/me", error(401, "unauthenticated"));
		await page.goto("/account/email");
		await expect(page).toHaveURL(/\/accounts\/sign-in\?target=%2Faccount%2Femail$/);
	});

	test("@FR-045 @FR-046 sees and edits the profile", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me, { body: { ...own, alias: "ana.rr" } }).on("PUT /accounts/me/profile", error(422, "invalid_request", { fields: [{ field: "alias", rule: "taken" }] }), { status: 204 });
		await page.goto("/account");
		await expect(heading(page, "Hola, Ana")).toBeVisible();
		await expect(page.getByText("14 de marzo de 1994")).toBeVisible();
		await page.getByRole("button", { name: "Editar mis datos" }).click();
		const alias = page.getByLabel("Alias (opcional)");
		await alias.fill("ana.x");
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Ya está en uso. Elige otro.")).toBeVisible();
		await alias.fill("ana.rr");
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Guardamos tus datos.")).toBeVisible();
		await expect(page.getByText("ana.rr")).toBeVisible();
		expect(engine.calls.find(({ key }) => key.startsWith("PUT"))?.headers["x-csrf-token"]).toBe("a1");
	});

	test("@FR-044 a session that ended while editing says so", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me).on("PUT /accounts/me/profile", error(401, "unauthenticated"));
		await page.goto("/account");
		await page.getByRole("button", { name: "Editar mis datos" }).click();
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Tu sesión venció y el cambio no se guardó.")).toBeVisible();
		await page.getByRole("button", { name: "Volver a entrar" }).click();
		await expect(page).toHaveURL(/sign-in\?target=%2Faccount$/);
	});

	test("@FR-047 an old authentication is asked for again", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me).on("GET /accounts/me/sensitive", error(401, "insufficient_user_authentication"));
		await page.goto("/account");
		await page.getByRole("link", { name: "Cambiar la contraseña" }).click();
		await expect(page).toHaveURL(/sign-in\?target=%2Faccount%2Fpassword&recent=true/);
	});

	test("@FR-048 changes the e-mail with its code", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me, { body: { ...own, email: "ana.r@example.com" } }).on("GET /accounts/me/sensitive", ready).on("POST /accounts/me/email", { status: 202 }).on("POST /accounts/me/email/confirm", error(409, "conflict"), { status: 204 });
		await page.goto("/account/email");
		for (let i = 0; i < 2; i++) {
			await page.getByLabel("Correo nuevo").fill("ana.r@example.com");
			await page.getByRole("button", { name: "Enviar código" }).click();
			await expect(page.getByText("Seguirás entrando con ana@example.com")).toBeVisible();
			await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("492039");
			await page.getByRole("button", { name: "Confirmar" }).click();
			if (!i) await expect(page.getByText("No se pudo cambiar el correo; inténtalo con otro.")).toBeVisible();
		}
		await expect(page.getByText("Cambiamos el correo de tu cuenta.")).toBeVisible();
		await expect(page).toHaveURL(/\/account$/);
		await expect(page.getByText("ana.r@example.com")).toBeVisible();
	});

	test("@FR-049 changes the password and every session ends", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me).on("GET /accounts/me/sensitive", ready).on("PUT /accounts/me/password", { status: 204 });
		await page.goto("/account/password");
		await page.getByLabel("Contraseña nueva").fill("Camion#26");
		await page.getByRole("button", { name: "Cambiar contraseña" }).click();
		await expect(page.getByText("Estamos cerrando todas tus sesiones.")).toBeVisible();
	});

	test("@FR-050 @FR-051 @FR-052 retires an application", async ({ page, engine }) => {
		// Read again after the cancel and after the change.
		engine.on("GET /accounts/me", me, me, { body: { ...own, applications: { items: [], has_more: false } } }, { body: { ...own, applications: null } }).on("DELETE /accounts/me/applications/rutas", { status: 204 });
		await page.goto("/account");
		await expect(page.getByText("Desde el 1 de enero de 2027")).toBeVisible();
		await page.getByRole("button", { name: "Retirar el acceso de Rutas" }).click();
		await page.getByRole("button", { name: "Cancelar" }).click();
		expect(engine.calls.some(({ key }) => key.startsWith("DELETE"))).toBe(false);
		await page.getByRole("button", { name: "Retirar el acceso de Rutas" }).click();
		await page.getByRole("button", { name: "Retirar acceso", exact: true }).click();
		await expect(page.getByText("Ninguna aplicación tiene acceso a tu cuenta.")).toBeVisible();
		await page.reload();
		await expect(page.getByText("No podemos consultarlas ahora.")).toBeVisible();
		await expect(heading(page, "Hola, Ana")).toBeVisible();
	});

	test("@FR-053 deletes the account, not that of an administrator", async ({ page, engine }) => {
		engine.on("GET /accounts/me", me).on("GET /accounts/me/sensitive", ready).on("POST /accounts/me/deletion", error(409, "conflict"), { body: { due_at: "2027-01-31T12:00:00Z" } });
		await page.goto("/account/deletion");
		await expect(page.getByText(/Hasta el 31 de enero de 2027/)).toBeVisible();
		const button = page.getByRole("dialog").getByRole("button", { name: "Borrar mi cuenta" });
		await button.click();
		await expect(page.getByText("Un administrador no puede borrar su propia cuenta.")).toBeVisible();
		await button.click();
		await expect(page.getByText("Tu cuenta se borrará")).toBeVisible();
	});

	test("@FR-054 @FR-055 cancels the deletion once confirmed", async ({ page, engine }) => {
		engine.on("POST /accounts/cancel-deletion", { status: 204 }, error(400, "invalid_link"));
		await page.goto("/account/deletion/cancel?token=secreto");
		await expect(heading(page, "¿Recuperar tu cuenta?")).toBeVisible();
		expect(page.url()).not.toContain("secreto");
		expect(engine.calls).toEqual([]);
		await page.getByRole("button", { name: "Recuperar mi cuenta" }).click();
		await expect(heading(page, "Recuperaste tu cuenta")).toBeVisible();
		expect(engine.sent("POST /accounts/cancel-deletion")).toEqual([{ token: "secreto" }]);
		await page.goto("/account/deletion/cancel?token=usado");
		await page.getByRole("button", { name: "Recuperar mi cuenta" }).click();
		await expect(heading(page, "No se puede continuar")).toBeVisible();
	});
});

test("US-010 @FR-075 a sign-in that did not finish is told, and only repeats when asked", async ({ page, engine }) => {
	engine.on("GET /accounts/me", error(401, "unauthenticated"));
	await page.goto("/account/sign-in-failed");
	await expect(heading(page, "No pudimos iniciar tu sesión")).toBeVisible();
	expect(engine.calls).toEqual([]);
	await page.getByRole("link", { name: "Intentar de nuevo" }).click();
	await expect(page).toHaveURL(/\/accounts\/sign-in\?target=%2Faccount$/);
});
