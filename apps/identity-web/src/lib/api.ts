/** How long to wait for the engine before offering to try again (FR-005). */
export const TIMEOUT_MS = 10_000;

export type FieldIssue = { field: string; rule: string };

export type Failure =
	/** It did not answer, or said that it cannot now (FR-005). */
	| { kind: "unavailable"; correlationId?: string }
	/** The request does not exist or expired (FR-004). */
	| { kind: "gone"; correlationId?: string }
	/** The CSRF token was lost with its cookie: a new one is asked (FR-062). */
	| { kind: "csrf" }
	/** Too many attempts, or a blocked address (FR-008). */
	| { kind: "limited"; code: string; retryAfterSecs: number }
	/** Rejected fields (FR-007). */
	| { kind: "invalid"; issues: FieldIssue[] }
	/** Any other refusal; `code` is the one of the engine. */
	| { kind: "refused"; code: string; status: number; body: Record<string, unknown>; correlationId?: string };

export class ApiError extends Error {
	constructor(readonly failure: Failure) {
		super(failure.kind);
		this.name = "ApiError";
	}
}

type Method = "GET" | "POST" | "PUT" | "DELETE";
type Json = Record<string, unknown>;

const record = (value: unknown): Json =>
	typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Json) : {};
const text = (value: unknown) => (typeof value === "string" ? value : undefined);

function retryAfter(response: Response, body: Json): number {
	// The body tells the time left; the header may carry the whole block.
	const secs = Number(body.retry_after_secs ?? response.headers.get("retry-after"));
	return Number.isFinite(secs) && secs > 0 ? Math.ceil(secs) : 1;
}

function failureOf(response: Response, body: Json): Failure {
	const code = text(body.error) ?? "";
	const correlationId = text(body.correlation_id);
	if (response.status === 429) return { kind: "limited", code, retryAfterSecs: retryAfter(response, body) };
	if (code === "csrf_invalid") return { kind: "csrf" };
	if (response.status === 404 && code === "not_found") return { kind: "gone", correlationId };
	if (response.status === 422 && Array.isArray(body.fields)) {
		const issues = body.fields.map(record).flatMap(({ field, rule }) => {
			const issue = { field: text(field), rule: text(rule) };
			return issue.field && issue.rule ? [{ field: issue.field, rule: issue.rule }] : [];
		});
		return { kind: "invalid", issues };
	}
	// `code_not_sent` is a 502 with something to tell; the rest are outages.
	if (response.status >= 500 && code !== "code_not_sent") return { kind: "unavailable", ...(correlationId ? { correlationId } : {}) };
	return { kind: "refused", code, status: response.status, body, correlationId };
}

/** One request to the engine. Throws `ApiError`; never logs what it carries. */
export async function request(
	method: Method,
	path: string,
	options: { csrf?: string; body?: Json; fetcher?: typeof fetch } = {},
): Promise<Json> {
	const headers: Record<string, string> = { accept: "application/json" };
	if (options.csrf !== undefined) headers["x-csrf-token"] = options.csrf;
	if (method !== "GET") headers["content-type"] = "application/json";
	let response: Response;
	let body: Json;
	try {
		// The default `cors` mode is kept on purpose: with `same-origin` and the
		// `no-referrer` policy, browsers send `Origin: null` and the engine refuses.
		response = await (options.fetcher ?? fetch)(path, {
			method,
			headers,
			credentials: "same-origin",
			cache: "no-store",
			redirect: "error",
			body: method === "GET" ? undefined : JSON.stringify(options.body ?? {}),
			signal: AbortSignal.timeout(TIMEOUT_MS),
		});
		const raw = await response.text();
		body = raw === "" ? {} : record(JSON.parse(raw));
	} catch {
		throw new ApiError({ kind: "unavailable" });
	}
	if (!response.ok) throw new ApiError(failureOf(response, body));
	return body;
}

/**
 * Sends changes with the CSRF token of a part of the engine, kept in memory
 * only. A refused token is forgotten, so repeating the send asks for another.
 */
export function protectedClient(readToken: () => Promise<string>) {
	let token: Promise<string> | undefined;
	return {
		async send(method: Exclude<Method, "GET">, path: string, body?: Json, fetcher?: typeof fetch): Promise<Json> {
			token ??= readToken();
			try {
				return await request(method, path, { csrf: await token, body, fetcher });
			} catch (error) {
				const failure = error instanceof ApiError ? error.failure.kind : "unavailable";
				if (failure === "csrf" || failure === "unavailable") token = undefined;
				throw error;
			}
		},
	};
}
