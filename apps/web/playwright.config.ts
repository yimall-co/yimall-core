import { defineConfig, devices } from "@playwright/test";

const server = (port: number, delivery: "accept" | "fail") => ({
	command: `pnpm start --port ${port}`,
	url: `http://localhost:${port}`,
	reuseExistingServer: false,
	env: { CONTACT_DELIVERY_FAKE: delivery },
});

export default defineConfig({
	testDir: "e2e",
	fullyParallel: true,
	// WebGL in software is heavy: more workers only make timing flaky.
	workers: 4,
	reporter: [["list"]],
	use: { baseURL: "http://localhost:3100", ...devices["Desktop Chrome"] },
	webServer: [server(3100, "accept"), server(3101, "fail")],
});
