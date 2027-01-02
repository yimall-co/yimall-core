import { test as base, expect, type Page, type Request } from "@playwright/test";

export type Reply = { status?: number; body?: unknown; headers?: Record<string, string> };
type Handler = Reply | ((request: Request) => Reply | Promise<Reply>);

/** The engine, by «METHOD /path». A list answers in order and repeats its last. */
export class Engine {
	readonly calls: { key: string; body: Record<string, unknown>; headers: Record<string, string> }[] = [];
	private readonly handlers = new Map<string, Handler[]>();
	readonly unexpected: string[] = [];

	constructor(private readonly page: Page) {}

	on(key: string, ...handlers: Handler[]) {
		this.handlers.set(key, [...handlers]);
		return this;
	}

	sent = (key: string) => this.calls.filter((call) => call.key === key).map((call) => call.body);

	async start() {
		this.on("GET /authn/csrf", { body: { csrf_token: "csrf-1" } });
		// The way back to the engine, and any navigation to it.
		await this.page.route(/\/(authorize|accounts\/sign-in)(\/|\?)/, (route) => route.fulfill({ contentType: "text/html", body: "<h1>motor</h1>" }));
		await this.page.route(/\/(authn|consent\/interactions|accounts\/(me|register|verify-email|resend-code|terms|cancel-deletion))(\/|$)/, async (route) => {
			const request = route.request();
			const key = `${request.method()} ${new URL(request.url()).pathname}`;
			this.calls.push({ key, body: (request.postDataJSON() as Record<string, unknown> | null) ?? {}, headers: request.headers() });
			const queue = this.handlers.get(key);
			if (!queue?.length) {
				this.unexpected.push(key);
				return route.fulfill({ status: 500, body: "{}" });
			}
			const handler = queue.length > 1 ? queue.shift()! : queue[0]!;
			const reply = typeof handler === "function" ? await handler(request) : handler;
			const empty = reply.status === 204 || reply.status === 202;
			return route.fulfill({ status: reply.status ?? 200, contentType: "application/json", headers: reply.headers, body: empty && !reply.body ? "" : JSON.stringify(reply.body ?? {}) });
		});
	}
}

export const error = (status: number, code: string, extra: object = {}): Reply => ({ status, body: { error: code, error_description: "…", ...extra } });
export const back = (id = "r1"): Reply => ({ body: { action: "return_to_authorization", location: `/authorize/resume/${id}` } });
export const R = "/authn/requests/r1";

/** Every test also fails with a policy violation, a script error or a call nobody expected. */
export const test = base.extend<{ engine: Engine }>({
	engine: async ({ page }, use) => {
		const problems: string[] = [];
		page.on("pageerror", (e) => problems.push(e.message));
		page.on("console", (m) => /Content Security Policy|Warning:|Minified React/.test(m.text()) && problems.push(m.text()));
		const engine = new Engine(page);
		await engine.start();
		await use(engine);
		expect(problems).toEqual([]);
		expect(engine.unexpected).toEqual([]);
	},
});
export { expect };
export const heading = (page: Page, name: string | RegExp) => page.getByRole("heading", { level: 1, name });
