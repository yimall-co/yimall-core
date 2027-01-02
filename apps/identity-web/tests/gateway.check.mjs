// Checks the gateway of docker/caddy against a stub of the engine that echoes
// what it receives. Usage: node tests/gateway.check.mjs <https port> <web|engine>
// where the second argument is who answers the three groups of screens.
import assert from "node:assert/strict";
import { request } from "node:https";

const [port, screens] = [Number(process.argv[2]), process.argv[3]];
const get = (path, headers = {}) =>
	new Promise((resolve, reject) => {
		request({ host: "127.0.0.1", port, path, headers: { host: "localhost:8443", ...headers }, servername: "localhost", rejectUnauthorized: false }, (response) => {
			let body = "";
			response.on("data", (chunk) => (body += chunk));
			response.on("end", () => resolve({ status: response.statusCode, headers: response.headers, body }));
		})
			.on("error", reject)
			.end();
	});

for (const path of ["/authorize", "/authn/csrf", "/accounts/me", "/consent/interactions/r1", "/account/callback", "/accounts", "/signin/style.css", "/consent/style.css", "/account/style.css"]) {
	const { body } = await get(path);
	assert.match(body, new RegExp(`^engine GET ${path} `), path);
}

// BR-029: one address, the one the gateway sees.
const forged = await get("/authorize", { "x-forwarded-for": "203.0.113.7" });
assert.match(forged.body, /host=localhost:8443 xff=\d+\.\d+\.\d+\.\d+$/);
assert.doesNotMatch(forged.body, /203\.0\.113\.7/);

for (const path of ["/signin/requests/r1", "/signin/logout?request=r1", "/consent/requests/r1", "/account", "/account/email"]) {
	const { status, headers, body } = await get(path);
	if (screens === "engine") {
		assert.match(body, /^engine GET /, path);
		continue;
	}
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

if (screens === "web") {
	const page = (await get("/account")).body;
	for (const [, asset] of page.matchAll(/(?:src|href)="(\/identity-web\/[^"]+)"/g)) {
		const { status, headers } = await get(asset);
		assert.equal(status, 200, asset);
		assert.equal(headers["x-content-type-options"], "nosniff", asset);
		if (asset.includes("/assets/")) assert.match(headers["cache-control"], /immutable/, asset);
	}
}
assert.equal((await get("/identity-web/nothing.js")).status, 404);
console.log(`gateway ok (${screens})`);
