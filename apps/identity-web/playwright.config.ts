import { defineConfig, devices } from "@playwright/test";

const PORT = 4183;

/** Against the production build and its content security policy, with the engine faked in `e2e/engine.ts`. */
export default defineConfig({
	testDir: "e2e",
	fullyParallel: true,
	workers: 4,
	reporter: [["list"]],
	use: { baseURL: `http://localhost:${PORT}` },
	projects: [
		{ name: "chrome", use: { ...devices["Desktop Chrome"], channel: "chrome" } },
		{ name: "phone", use: { ...devices["Pixel 7"], channel: "chrome" }, testMatch: /(appearance|signin)\.spec/ },
	],
	webServer: { command: `pnpm vite preview --port ${PORT} --strictPort`, url: `http://localhost:${PORT}/identity-web/`, reuseExistingServer: false },
});
