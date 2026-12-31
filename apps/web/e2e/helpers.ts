import { devices, type Page } from "@playwright/test";

export const AGENTS = {
	mobile: devices["Pixel 7"].userAgent,
	tablet: devices["Galaxy Tab S4"].userAgent,
	desktop: devices["Desktop Chrome"].userAgent,
} as const;

/** Most tests are not about the intro: the visit counts as a returning one. */
export const skipIntro = (page: Page) => page.addInitScript(() => localStorage.setItem("yimall-intro", "seen"));

/** The rate limit is per connection, so each test uses its own address. */
export const ownAddress = (page: Page) =>
	page.setExtraHTTPHeaders({ "x-forwarded-for": `10.${[1, 2, 3].map(() => Math.floor(Math.random() * 255)).join(".")}` });

export const collectErrors = (page: Page) => {
	const errors: string[] = [];
	page.on("pageerror", (error) => errors.push(error.message));
	page.on("console", (message) => {
		// Vercel's analytics scripts only exist on Vercel.
		if (message.type() === "error" && !message.location().url.includes("/_vercel/")) errors.push(message.text());
	});
	return errors;
};
