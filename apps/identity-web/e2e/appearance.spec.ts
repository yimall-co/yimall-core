import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { type Engine, error, expect, heading, R, test } from "./engine";

const own = { csrf_token: "a1", email: "una.direccion.bastante.larga@subdominio.example.com", pending_email: null, given_name: "Ana", family_name: "Restrepo Gil", birth_date: "1994-03-14", alias: null, phone: "+573005550100", is_administrator: false, applications: { items: [{ client_id: "rutas", name: "Rutas", since: "2027-01-01T12:00:00Z", permissions: ["acceso a tu correo"] }], has_more: false } };
const password = async (page: Page) => {
	await page.getByLabel("Correo").fill("ana@example.com");
	await page.keyboard.press("Enter");
};

type Screen = { path: string; ready: string | RegExp; engine: (engine: Engine) => void; act?: (page: Page) => Promise<void> };
const login = (engine: Engine) => void engine.on(`POST ${R}/resolve`, { body: { action: "login", login_hint: null } });
const register = (engine: Engine) => void engine.on(`POST ${R}/resolve`, { body: { action: "self_registration" } }).on("GET /accounts/terms", { body: {} });
const account = (engine: Engine) => void engine.on("GET /accounts/me", { body: own }).on("GET /accounts/me/sensitive", { body: { deletion_due_at: "2027-01-31T12:00:00Z" } });
const SCREENS: Record<string, Screen> = {
	email: { path: "/signin/requests/r1", ready: "Inicia sesión", engine: login },
	password: { path: "/signin/requests/r1", ready: "Escribe tu contraseña", engine: login, act: password },
	"wrong password": {
		path: "/signin/requests/r1",
		ready: "Escribe tu contraseña",
		engine: (e) => { login(e); e.on(`POST ${R}/login`, error(401, "invalid_credentials")); },
		act: async (page) => { await password(page); await page.getByLabel("Contraseña", { exact: true }).fill("x"); await page.keyboard.press("Enter"); await page.getByText("Credenciales incorrectas.").waitFor(); },
	},
	"birth date": {
		path: "/signin/requests/r1",
		ready: /cuándo naciste/,
		engine: register,
		act: async (page) => {
			await page.getByLabel("Correo").fill("ana@example.com"); await page.keyboard.press("Enter");
			await page.getByLabel("Nombre").fill("Ana"); await page.getByLabel("Apellidos").fill("Gil"); await page.keyboard.press("Enter");
			await page.getByLabel("Mes").selectOption("septiembre"); await page.getByRole("button", { name: "Siguiente" }).click();
		},
	},
	consent: { path: "/consent/requests/r1", ready: /quiere acceder/, engine: (e) => void e.on("GET /consent/interactions/r1", { body: { action: "consent", csrf_token: "c", shown_to: "s", client: { name: "Rutas", logo_uri: null, client_uri: null, policy_uri: "https://rutas.example/p", tos_uri: "https://rutas.example/t" }, permissions: ["acceso a tu correo electrónico"] } }) },
	account: { path: "/account", ready: "Hola, Ana", engine: account },
	"change password": { path: "/account/password", ready: "Hola, Ana", engine: account, act: async (page) => void (await page.getByLabel("Contraseña nueva").waitFor()) },
	error: { path: "/signin/nada", ready: "No se puede continuar", engine: () => {} },
};

for (const scheme of ["light", "dark"] as const) {
	for (const [name, screen] of Object.entries(SCREENS)) {
		test(`US-014 @FR-056 @NFR-001 ${name}, ${scheme}`, async ({ page, engine }, info) => {
			await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
			screen.engine(engine);
			await page.goto(screen.path);
			await screen.act?.(page);
			// A dialog hides the page behind it from assistive technology.
			await expect(page.locator("h1", { hasText: screen.ready })).toBeVisible();
			const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
			expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
			expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
			if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${info.project.name}-${name}-${scheme}.png`.replaceAll(" ", "-") });
		});
	}
}

test("US-014 no step overflows at 320 px", async ({ page, engine }) => {
	await page.setViewportSize({ width: 320, height: 640 });
	for (const screen of Object.values(SCREENS)) {
		screen.engine(engine);
		await page.goto(screen.path);
		await screen.act?.(page);
		await page.waitForTimeout(300);
		expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), screen.path).toBeLessThanOrEqual(0);
	}
});

test("US-014 @FR-057 @FR-058 @FR-072 @FR-073 steps, symbol and preferences", async ({ page, engine }) => {
	login(engine);
	await page.goto("/signin/requests/r1");
	await heading(page, "Inicia sesión").waitFor();
	await expect(page).toHaveTitle("Inicia sesión · Yimall");
	expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY");
	const piece = page.locator("svg[data-done] path").first();
	const before = await piece.evaluate((e) => e.style.transform);
	await password(page);
	await expect(page).toHaveTitle("Escribe tu contraseña · Yimall");
	expect(await piece.evaluate((e) => e.style.transform)).not.toBe(before);
	await page.emulateMedia({ reducedMotion: "reduce", contrast: "more" });
	expect(await piece.evaluate((e) => getComputedStyle(e).transitionDuration)).toBe("0s");
	expect(await page.locator(".glass").evaluate((e) => getComputedStyle(e).backdropFilter)).toBe("none");
});

test("US-015 @FR-059 @FR-060 nothing secret stays and nobody else is called", async ({ page, engine, baseURL }) => {
	const foreign: string[] = [];
	const logs: string[] = [];
	page.on("request", (request) => !request.url().startsWith(baseURL!) && foreign.push(request.url()));
	page.on("console", (message) => logs.push(message.text()));
	login(engine);
	engine.on(`POST ${R}/login`, error(401, "invalid_credentials"));
	await page.goto("/signin/requests/r1");
	await password(page);
	await page.getByLabel("Contraseña", { exact: true }).fill("Camion#2026");
	await page.keyboard.press("Enter");
	await page.getByText("Credenciales incorrectas.").waitFor();
	const kept = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie, location.href, history.state]));
	for (const secret of ["Camion#2026", "csrf-1"]) expect(kept + logs.join()).not.toContain(secret);
	expect(foreign).toEqual([]);
});

test("US-001 @FR-009 without JavaScript", async ({ browser, baseURL }) => {
	const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
	const page = await context.newPage();
	await page.goto("/signin/requests/r1");
	await expect(page.locator("noscript h1")).toBeVisible();
	await context.close();
});
