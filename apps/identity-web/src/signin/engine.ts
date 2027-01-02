import { i18n } from "../i18n";
import { protectedClient, request } from "../lib/api";
import { sameOrigin } from "../lib/location";
import { readAuthnToken, readStep, requestPath, type Step } from "../lib/steps";

const client = protectedClient(readAuthnToken);
const text = (value: unknown) => (typeof value === "string" ? value : "");
const list = (value: unknown) => (Array.isArray(value) ? (value as unknown[]) : []);

export class UnknownStep extends Error {}

/** One action of a pending request, and the step that follows. */
export async function act(id: string, step: string, body?: Record<string, unknown>): Promise<Step> {
	const next = readStep(await client.send("POST", requestPath(id, step), body));
	if (!next) throw new UnknownStep();
	return next;
}

export const send = (path: string, body?: Record<string, unknown>) => client.send("POST", path, body);
export const sendTo = (id: string, step: string, body?: Record<string, unknown>) => send(requestPath(id, step), body);

export type Factor = "totp" | "email" | "backup_code";
export async function readFactors(id: string, step: string): Promise<Factor[]> {
	const body = await request("GET", requestPath(id, step));
	const factors = list(body.factors).filter((f): f is Factor => f === "totp" || f === "email");
	return body.backup_code === true ? [...factors, "backup_code"] : factors;
}

export type OpenSession = { sid: string; email: string };
export const readSessions = (value: unknown): OpenSession[] =>
	list(value).flatMap((session) => {
		const { sid, email } = (session ?? {}) as Record<string, unknown>;
		return typeof sid === "string" ? [{ sid, email: text(email) || i18n.t("signin:unknownAccount") }] : [];
	});

/** Leaves for an address of the engine. `false` if it is not of this origin (FR-003). */
export function follow(location: unknown): boolean {
	const url = sameOrigin(location, window.location.origin);
	if (url) window.location.assign(url);
	return url !== null;
}
