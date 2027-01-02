import { readFileSync } from "node:fs";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Connect, Plugin } from "vite";
import { defineConfig } from "vitest/config";

const SCREENS = /^\/(signin|consent\/requests|account)(\/|$|\?)/;
/** The policy of production, read from its only source so that both agree (NFR-003). */
const policy = (images: string) =>
	(/Content-Security-Policy "(default-src 'none'; script-src[^"]+)"/.exec(readFileSync(new URL("../../docker/caddy/identity.caddy", import.meta.url), "utf8"))?.[1] ?? "").replace("{args[0]}", images);

/** What Caddy does: the same page for every screen, with its headers. */
const screens = (strict: boolean): Connect.NextHandleFunction => (request, response, next) => {
	const url = request.url ?? "";
	if (SCREENS.test(url) && !url.startsWith("/account/callback")) {
		if (strict) response.setHeader("Content-Security-Policy", policy(url.startsWith("/consent/") ? "'self' https:" : "'self'"));
		response.setHeader("Referrer-Policy", "no-referrer");
		request.url = "/identity-web/index.html";
	}
	next();
};
const serveScreens: Plugin = {
	name: "serve-screens",
	configureServer: (server) => void server.middlewares.use(screens(false)),
	configurePreviewServer: (server) => void server.middlewares.use(screens(true)),
};

export default defineConfig({
	// A prefix of its own: it never collides with a route of the engine.
	base: "/identity-web/",
	plugins: [react(), tailwindcss(), serveScreens],
	// The content security policy allows no `data:` resources.
	build: { assetsInlineLimit: 0, modulePreload: { polyfill: false } },
	test: { include: ["tests/**/*.test.ts"], environment: "node" },
});
