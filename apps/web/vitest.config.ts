import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const dir = (path: string) => fileURLToPath(new URL(path, import.meta.url));
// Same aliases as tsconfig.json.
const alias = Object.fromEntries(
	Object.entries({
		app: "./src/app",
		components: "./src/components",
		ui: "./src/components/ui",
		layouts: "./src/components/layouts",
		features: "./src/components/features",
		pages: "./src/components/pages",
		env: "./src/env",
		lib: "./src/lib",
		shared: "./src/shared",
		messages: "./messages",
	}).map(([name, path]) => [name, dir(path)]),
);

export default defineConfig({
	resolve: { alias },
	oxc: { jsx: { runtime: "automatic" } },
	test: { include: ["tests/**/*.test.{ts,tsx}"], environment: "node" },
});
