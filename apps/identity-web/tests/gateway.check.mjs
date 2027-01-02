// Checks the gateways of docker/caddy against a stub of the engine that echoes
// what it receives. Usage: node tests/gateway.check.mjs <port> [render]
// Without `render`, the local gateway (HTTPS); with it, the one of Render (HTTP).
import assert from "node:assert/strict";
import http from "node:http";
import https from "node:https";

const port = Number(process.argv[2]);
const render = process.argv[3] === "render";
const { request } = render ? http : https;
const HOST = render ? "idp.yimall.co" : "localhost:8443";
const get = (path, headers = {}) =>
	new Promise((resolve, reject) => {
		request({ host: "127.0.0.1", port, path, headers: { host: HOST, ...headers }, servername: "localhost", rejectUnauthorized: false }, (response) => {
			let body = "";
			response.on("data", (chunk) => (body += chunk));
			response.on("end", () => resolve({ status: response.statusCode, headers: response.headers, body }));
		})
			.on("error", reject)
			.end();
	});

for (const path of ["/", "/authorize", "/authn/csrf", "/accounts/me", "/consent/interactions/r1", "/account/callback", "/accounts", "/consent/grants"]) {
	const { body } = await get(path);
	assert.match(body, new RegExp(`^engine GET ${path} `), path);
}

// BR-029: one address, the one the gateway sees.
const forged = await get("/authorize", { "x-forwarded-for": "203.0.113.7" });
assert.match(forged.body, new RegExp(`host=${HOST} xff=\\d+\\.\\d+\\.\\d+\\.\\d+$`));
assert.doesNotMatch(forged.body, /203\.0\.113\.7/);

if (render) {
	// Cloudflare writes this one; what the client put in the other does not count.
	const real = await get("/authorize", { "x-forwarded-for": "203.0.113.7, 198.51.100.1", "cf-connecting-ip": "192.0.2.9" });
	assert.match(real.body, / xff=192\.0\.2\.9$/);
	assert.equal((await get("/gateway-health")).status, 200);
	for (const path of ["/health", "/health/ready", "/health/live"]) assert.equal((await get(path)).status, 404, path);
}

for (const path of ["/signin/requests/r1", "/signin/logout?request=r1", "/signin/signed-out", "/consent/requests/r1", "/account", "/account/email", "/account/sign-in-failed"]) {
	const { status, headers, body } = await get(path);
	assert.equal(status, 200, path);
	assert.match(body, /<div id="root">/, path);
	// FR-063, NFR-003
	assert.equal(headers["strict-transport-security"], "max-age=31536000; includeSubDomains");
	assert.equal(headers["x-content-type-options"], "nosniff");
	assert.equal(headers["referrer-policy"], "no-referrer");
	assert.equal(headers["cache-control"], "no-store");
	const policy = headers["content-security-policy"];
	assert.match(policy, /^default-src 'none'; script-src 'self'; style-src 'self';/);
	assert.match(policy, /frame-ancestors 'none'$/);
	assert.doesNotMatch(policy, /unsafe/);
	const images = path.startsWith("/consent/") ? "img-src 'self' https:;" : "img-src 'self';";
	assert.ok(policy.includes(images), `${path}: ${policy}`);
}

const page = (await get("/account")).body;
for (const [, asset] of page.matchAll(/(?:src|href)="(\/identity-web\/[^"]+)"/g)) {
	const { status, headers } = await get(asset);
	assert.equal(status, 200, asset);
	assert.equal(headers["x-content-type-options"], "nosniff", asset);
	if (asset.includes("/assets/")) assert.match(headers["cache-control"], /immutable/, asset);
}
assert.equal((await get("/identity-web/nothing.js")).status, 404);
console.log("gateway ok");
