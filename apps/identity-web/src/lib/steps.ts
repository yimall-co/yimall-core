import { request } from "./api";

/** What the engine asks to show next (FR-111 of `authentication`). */
export type Step =
	| { action: "return_to_authorization"; location: string }
	| { action: "login"; loginHint: string | null }
	| { action: "select_account"; accounts: { sub: string; email: string }[] }
	| { action: "second_factor" }
	| { action: "factor_enrollment" }
	| { action: "self_registration" };

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** `null`: an answer this version does not know. It is shown as an error. */
export function readStep(body: Record<string, unknown>): Step | null {
	switch (body.action) {
		case "return_to_authorization":
			return typeof body.location === "string" ? { action: body.action, location: body.location } : null;
		case "login":
			return { action: body.action, loginHint: typeof body.login_hint === "string" ? body.login_hint : null };
		case "select_account": {
			const accounts = Array.isArray(body.accounts) ? body.accounts : [];
			return {
				action: body.action,
				accounts: accounts.flatMap((account) =>
					isRecord(account) && typeof account.sub === "string" && typeof account.email === "string"
						? [{ sub: account.sub, email: account.email }]
						: [],
				),
			};
		}
		case "second_factor":
		case "factor_enrollment":
		case "self_registration":
			return { action: body.action };
		default:
			return null;
	}
}

export const requestPath = (id: string, step: string) => `/authn/requests/${encodeURIComponent(id)}/${step}`;

/** The CSRF token of `/authn`, and the cookies the browser needs. */
export async function readAuthnToken(fetcher?: typeof fetch): Promise<string> {
	const body = await request("GET", "/authn/csrf", { fetcher });
	return typeof body.csrf_token === "string" ? body.csrf_token : "";
}
