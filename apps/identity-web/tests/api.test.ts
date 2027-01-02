import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, type Failure, protectedClient, request, TIMEOUT_MS } from "../src/lib/api";
import { sameOrigin } from "../src/lib/location";
import { readStep, requestPath } from "../src/lib/steps";

const answer = (status: number, body?: unknown, headers?: HeadersInit) =>
	new Response(body === undefined ? null : JSON.stringify(body), { status, headers });
const replying = (...responses: Response[]) => {
	const fetcher = vi.fn<typeof fetch>();
	for (const response of responses) fetcher.mockResolvedValueOnce(response);
	return fetcher;
};
const failure = async (fetcher: typeof fetch): Promise<Failure> => {
	const error = await request("POST", "/x", { fetcher }).catch((caught: unknown) => caught);
	if (!(error instanceof ApiError)) throw new Error("it did not fail");
	return error.failure;
};

describe("request", () => {
	afterEach(() => vi.useRealTimers());

	// FR-061
	it("sends the token and the body as JSON to this origin", async () => {
		const fetcher = replying(answer(200, { action: "login" }));
		await request("POST", "/x", { csrf: "token", body: { code: "492039" }, fetcher });
		const [path, init] = fetcher.mock.calls[0]!;
		expect(path).toBe("/x");
		expect(init).toMatchObject({ body: '{"code":"492039"}', credentials: "same-origin" });
		expect(init?.headers).toMatchObject({ "x-csrf-token": "token", "content-type": "application/json" });
		expect(init?.mode, "another mode makes the browser send Origin: null").toBeUndefined();
	});

	it("accepts an empty answer", async () => {
		expect(await request("DELETE", "/x", { fetcher: replying(answer(204)) })).toEqual({});
	});

	// FR-005
	it("gives up after ten seconds, and treats an outage the same", async () => {
		expect(TIMEOUT_MS).toBe(10_000);
		const signal = new AbortController();
		const timeout = vi.spyOn(AbortSignal, "timeout").mockReturnValue(signal.signal);
		const hanging: typeof fetch = (_, init) =>
			new Promise((_, reject) => init?.signal?.addEventListener("abort", () => reject(new Error("aborted"))));
		const pending = failure(hanging);
		signal.abort();
		expect(await pending).toEqual({ kind: "unavailable" });
		expect(timeout).toHaveBeenCalledWith(10_000);
		timeout.mockRestore();
		for (const response of [answer(503, { error: "temporarily_unavailable" }), new Response("<html>", { status: 502 })]) {
			expect(await failure(replying(response))).toEqual({ kind: "unavailable" });
		}
	});

	// FR-004, FR-010
	it("tells a request that is gone, with its correlation id", async () => {
		const fetcher = replying(answer(404, { error: "not_found", correlation_id: "c0ffee01" }));
		expect(await failure(fetcher)).toEqual({ kind: "gone", correlationId: "c0ffee01" });
	});

	// FR-008
	it("prefers the time left of the body to the whole block of the header", async () => {
		const headers = { "retry-after": "300" };
		const left = replying(answer(429, { error: "too_many_attempts", retry_after_secs: 42 }, headers));
		expect(await failure(left)).toMatchObject({ kind: "limited", retryAfterSecs: 42 });
		const blocked = replying(answer(429, { error: "too_many_requests" }, headers));
		expect(await failure(blocked)).toMatchObject({ kind: "limited", retryAfterSecs: 300 });
	});

	// FR-007
	it("keeps each rejected field", async () => {
		const fields = [{ field: "alias", rule: "taken" }, { field: 3 }];
		expect(await failure(replying(answer(422, { error: "invalid_request", fields })))).toEqual({
			kind: "invalid",
			issues: [{ field: "alias", rule: "taken" }],
		});
	});

	it("gives any other refusal with its code, also a code that was not sent", async () => {
		const wrong = replying(answer(401, { error: "invalid_credentials" }));
		expect(await failure(wrong)).toMatchObject({ kind: "refused", code: "invalid_credentials", status: 401 });
		const unsent = replying(answer(502, { error: "code_not_sent", factors: ["totp"] }));
		expect(await failure(unsent)).toMatchObject({ kind: "refused", code: "code_not_sent" });
	});
});

// FR-061, FR-062
describe("protectedClient", () => {
	it("reads the token once, and another after it is refused", async () => {
		const readToken = vi.fn().mockResolvedValueOnce("old").mockResolvedValueOnce("new");
		const client = protectedClient(readToken);
		const fetcher = replying(answer(200, {}), answer(403, { error: "csrf_invalid" }), answer(200, {}));
		await client.send("POST", "/a", {}, fetcher);
		await expect(client.send("POST", "/b", {}, fetcher)).rejects.toMatchObject({ failure: { kind: "csrf" } });
		await client.send("POST", "/b", {}, fetcher);
		const sent = fetcher.mock.calls.map(([, init]) => (init?.headers as Record<string, string>)["x-csrf-token"]);
		expect(sent).toEqual(["old", "old", "new"]);
	});

	it("does not keep a token that could not be read", async () => {
		const readToken = vi.fn().mockRejectedValueOnce(new ApiError({ kind: "unavailable" })).mockResolvedValueOnce("ok");
		const client = protectedClient(readToken);
		const fetcher = replying(answer(200, {}));
		await expect(client.send("POST", "/a", {}, fetcher)).rejects.toBeInstanceOf(ApiError);
		await client.send("POST", "/a", {}, fetcher);
		expect(readToken).toHaveBeenCalledTimes(2);
	});
});

// FR-002, FR-003
describe("sameOrigin", () => {
	const origin = "https://idp.example";
	it("follows only addresses of this origin", () => {
		expect(sameOrigin("/authorize/resume/req-1", origin)).toBe("https://idp.example/authorize/resume/req-1");
		for (const bad of ["https://otro.example/x", "//otro.example/x", "/\\otro.example", "javascript:alert(1)", "", null]) {
			expect(sameOrigin(bad, origin), String(bad)).toBeNull();
		}
	});
});

// FR-001
describe("readStep", () => {
	it("reads every step of the engine and nothing else", () => {
		expect(readStep({ action: "login", login_hint: "ana@example.com" })).toEqual({
			action: "login",
			loginHint: "ana@example.com",
		});
		expect(readStep({ action: "login", login_hint: null })).toEqual({ action: "login", loginHint: null });
		expect(readStep({ action: "select_account", accounts: [{ sub: "a", email: "b" }, {}] })).toEqual({
			action: "select_account",
			accounts: [{ sub: "a", email: "b" }],
		});
		for (const action of ["second_factor", "factor_enrollment", "self_registration"]) {
			expect(readStep({ action })).toEqual({ action });
		}
		for (const bad of [{}, { action: "new" }, { action: "return_to_authorization" }]) expect(readStep(bad)).toBeNull();
	});

	it("never lets the id change the path", () => {
		expect(requestPath("../x?y", "login")).toBe("/authn/requests/..%2Fx%3Fy/login");
	});
});
