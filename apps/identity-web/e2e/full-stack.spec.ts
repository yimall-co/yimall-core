import { createHash, randomBytes } from "node:crypto";
import { type Browser, expect, type Page, test } from "@playwright/test";

/**
 * The same journey against the real engine, behind the real gateway. Only with
 * these variables:
 *
 *   FULL_STACK_ISSUER=https://localhost:8443
 *   FULL_STACK_CLIENT=<client_id of a third-party client>  (scripts/register_dev_clients.py)
 *   FULL_STACK_MAIL=http://127.0.0.1:8025                  (Mailpit)
 */
const ISSUER = process.env.FULL_STACK_ISSUER ?? "";
const CLIENT = process.env.FULL_STACK_CLIENT ?? "";
const MAIL = process.env.FULL_STACK_MAIL ?? "http://127.0.0.1:8025";
const CALLBACK = "https://localhost:3000/callback";

test.skip(!ISSUER || !CLIENT, "needs the real engine");
test.use({
	ignoreHTTPSErrors: true,
	// Nobody listens at the address of the application: any page there will do.
	launchOptions: { args: [`--host-resolver-rules=MAP localhost:3000 ${ISSUER ? new URL(ISSUER).host : "localhost"}`] },
});
test.setTimeout(120_000);

const tag = randomBytes(4).toString("hex");
const email = `ana.${tag}@example.com`;
const moved = `ana.nueva.${tag}@example.com`;
const PASSWORD = `Camion#${tag}A`;
const CHANGED = `Ruta#${tag}B`;
const read = new Set<string>();
let backup = "";

/** The newest unread message to an address. */
async function mail(to: string, find: RegExp): Promise<string> {
	let found = "";
	await expect
		.poll(
			async () => {
				const { messages } = (await (await fetch(`${MAIL}/api/v1/search?query=${encodeURIComponent(`to:${to}`)}`)).json()) as { messages: { ID: string }[] };
				for (const { ID } of messages.filter(({ ID }) => !read.has(ID))) {
					const { Text } = (await (await fetch(`${MAIL}/api/v1/message/${ID}`)).json()) as { Text: string };
					const match = find.exec(Text);
					if (match) {
						read.add(ID);
						found = match[1] ?? match[0];
						return true;
					}
				}
				return false;
			},
			{ timeout: 20_000 },
		)
		.toBe(true);
	return found;
}
const code = (to: string) => mail(to, /\b(\d{6})\b/);

async function open(browser: Browser): Promise<{ page: Page; problems: string[] }> {
	const page = await (await browser.newContext({ ignoreHTTPSErrors: true })).newPage();
	const problems: string[] = [];
	page.on("console", (m) => /Content Security Policy/.test(m.text()) && problems.push(m.text()));
	page.on("pageerror", (e) => problems.push(e.message));
	page.setDefaultTimeout(12_000);
	return { page, problems };
}
/** What the application receives. */
async function returned(page: Page, act: () => Promise<unknown>): Promise<URLSearchParams> {
	await act();
	await page.waitForURL(`${CALLBACK}**`);
	return new URL(page.url()).searchParams;
}
const authorize = (extra: Record<string, string> = {}) => {
	const verifier = randomBytes(32).toString("base64url");
	const params = { response_type: "code", client_id: CLIENT, redirect_uri: CALLBACK, scope: "openid profile email", state: tag, nonce: tag, code_challenge: createHash("sha256").update(verifier).digest("base64url"), code_challenge_method: "S256", ...extra };
	return `${ISSUER}/authorize?${new URLSearchParams(params)}`;
};
/** The sign-in of «Mi cuenta», once the engine closed every session. */
async function signedOut(page: Page) {
	await expect(async () => {
		await page.goto(`${ISSUER}/accounts/sign-in?target=/account`);
		await expect(page.getByRole("heading", { name: "Inicia sesión" })).toBeVisible({ timeout: 1500 });
	}).toPass({ timeout: 20_000 });
}
async function enter(page: Page, as: string, password: string) {
	await page.getByRole("heading", { name: "Inicia sesión" }).waitFor();
	await page.getByLabel("Correo").fill(as);
	await page.keyboard.press("Enter");
	await page.getByLabel("Contraseña", { exact: true }).fill(password);
	await page.keyboard.press("Enter");
}

test("registers, consents, manages the account and leaves", async ({ browser }) => {
	const { page, problems } = await open(browser);

	await test.step("registers in five steps and verifies the e-mail", async () => {
		await page.goto(authorize());
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await page.getByText("Paso 1 de 5").waitFor();
		await page.getByLabel("Correo").fill(email);
		await page.keyboard.press("Enter");
		await page.getByLabel("Nombre").fill("Ana");
		await page.getByLabel("Apellidos").fill("Restrepo");
		await page.keyboard.press("Enter");
		await page.getByLabel("Día").selectOption("14");
		await page.getByLabel("Mes").selectOption("marzo");
		await page.getByLabel("Año").selectOption("1994");
		await page.getByRole("button", { name: "Siguiente" }).click();
		await page.getByLabel("Contraseña", { exact: true }).fill(PASSWORD);
		await page.keyboard.press("Enter");
		await page.getByLabel(/Acepto los/).check();
		await page.getByRole("button", { name: "Crear cuenta" }).click();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(await code(email));
		await page.keyboard.press("Enter");
		await expect(page.getByRole("heading", { name: "Inicia sesión" })).toBeVisible();
	});

	await test.step("signs in, consents and returns with a code", async () => {
		await enter(page, email, "Mala#12345");
		await expect(page.getByText("Credenciales incorrectas.")).toBeVisible();
		await page.getByLabel("Contraseña", { exact: true }).fill(PASSWORD);
		await page.keyboard.press("Enter");
		await expect(page.getByRole("heading", { name: /quiere acceder a tu cuenta/ })).toBeVisible();
		const answer = await returned(page, () => page.getByRole("button", { name: "Permitir" }).click());
		expect(answer.get("code")).toBeTruthy();
		expect(answer.get("state")).toBe(tag);
	});

	await test.step("single sign-on shows nothing, and rejecting is told to the application", async () => {
		expect((await returned(page, () => page.goto(authorize()))).get("code")).toBeTruthy();
		await page.goto(authorize({ prompt: "consent" }));
		const answer = await returned(page, () => page.getByRole("button", { name: "Cancelar" }).click());
		expect(answer.get("error")).toBe("access_denied");
	});

	await test.step("sees the account, edits it and retires the application", async () => {
		await page.goto(`${ISSUER}/account`);
		await expect(page.getByRole("heading", { name: "Hola, Ana" })).toBeVisible();
		await page.getByRole("button", { name: "Editar mis datos" }).click();
		await page.getByLabel("Alias (opcional)").fill(`ana.${tag}`);
		await page.getByRole("button", { name: "Guardar" }).click();
		await expect(page.getByText("Guardamos tus datos.")).toBeVisible();
		await expect(page.getByText(`ana.${tag}`, { exact: true })).toBeVisible();
		await page.getByRole("button", { name: /Retirar el acceso/ }).click();
		await page.getByRole("button", { name: "Retirar acceso", exact: true }).click();
		await expect(page.getByText("Ninguna aplicación tiene acceso a tu cuenta.")).toBeVisible();
	});

	await test.step("changes the e-mail and the password", async () => {
		await page.goto(`${ISSUER}/account/email`);
		await page.getByLabel("Correo nuevo").fill(moved);
		await page.getByRole("button", { name: "Enviar código" }).click();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(await code(moved));
		await page.getByRole("button", { name: "Confirmar" }).click();
		await expect(page.getByText("Cambiamos el correo de tu cuenta.")).toBeVisible();
		await page.getByRole("link", { name: "Cambiar la contraseña" }).click();
		await page.getByLabel("Contraseña nueva").fill(CHANGED);
		await page.getByRole("button", { name: "Cambiar contraseña" }).click();
		await expect(page.getByText("Estamos cerrando todas tus sesiones.")).toBeVisible();
		// The sessions close by the outbox, a moment later (ADR-004).
		await signedOut(page);
		await enter(page, moved, CHANGED);
		await expect(page.getByRole("heading", { name: "Hola, Ana" })).toBeVisible();
	});

	await test.step("recovers the password in another browser", async () => {
		const other = await open(browser);
		await other.page.goto(authorize());
		await other.page.getByLabel("Correo").fill(moved);
		await other.page.keyboard.press("Enter");
		await other.page.getByRole("button", { name: "¿La olvidaste?" }).click();
		await other.page.getByRole("button", { name: "Enviar código" }).click();
		await other.page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(await code(moved));
		await other.page.keyboard.press("Enter");
		await other.page.getByLabel("Contraseña nueva").fill(PASSWORD);
		await other.page.keyboard.press("Enter");
		await expect(other.page.getByRole("heading", { name: /quiere acceder a tu cuenta/ })).toBeVisible();
		expect(other.problems).toEqual([]);
	});

	await test.step("enrolls a factor when the application asks for it", async () => {
		const other = await open(browser);
		await other.page.goto(authorize({ acr_values: "mfa" }));
		await enter(other.page, moved, PASSWORD);
		await other.page.getByRole("button", { name: "Con una app de códigos" }).click();
		await expect(other.page.getByRole("img", { name: "Código QR" })).toBeVisible();
		await other.page.getByRole("button", { name: "Atrás" }).click();
		await other.page.getByRole("button", { name: "Con un código por correo" }).click();
		await other.page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(await code(moved));
		await other.page.keyboard.press("Enter");
		backup = await other.page.getByRole("listitem").first().innerText();
		await other.page.getByLabel("Ya los guardé").check();
		await other.page.getByRole("button", { name: "Continuar" }).click();
		await expect(other.page.getByRole("heading", { name: /quiere acceder a tu cuenta/ })).toBeVisible();
		expect(other.problems).toEqual([]);
	});

	await test.step("deletes the account with its second factor, and recovers it", async () => {
		await page.goto(`${ISSUER}/account/deletion`);
		// The recovery closed this session.
		await enter(page, moved, PASSWORD);
		await page.getByRole("button", { name: "Enviar código" }).click();
		await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(await code(moved));
		await page.keyboard.press("Enter");
		await page.getByRole("dialog").getByRole("button", { name: "Borrar mi cuenta" }).click();
		await expect(page.getByText("Tu cuenta se borrará")).toBeVisible();
		await page.goto(await mail(moved, /https:\/\/\S+cancel\?token=\S+/));
		await page.getByRole("button", { name: "Recuperar mi cuenta" }).click();
		await expect(page.getByRole("heading", { name: "Recuperaste tu cuenta" })).toBeVisible();
	});

	await test.step("signs out", async () => {
		await signedOut(page);
		await enter(page, moved, PASSWORD);
		// The engine sends three codes every 15 minutes, and this account used them.
		await page.getByRole("button", { name: "Usar un código de respaldo" }).click();
		await page.getByLabel("Código de respaldo").fill(backup);
		await page.keyboard.press("Enter");
		await expect(page.getByRole("heading", { name: "Hola, Ana" })).toBeVisible();
		await page.getByRole("link", { name: "Cerrar sesión" }).click();
		await page.getByRole("button", { name: "Cerrar sesión" }).click();
		await expect(page.getByRole("heading", { name: "Cerraste la sesión" })).toBeVisible();
		await page.goto(`${ISSUER}/account`);
		await expect(page.getByRole("heading", { name: "Inicia sesión" })).toBeVisible();
	});
	expect(problems).toEqual([]);
});
