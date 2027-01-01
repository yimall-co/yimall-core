import type { MetadataRoute } from "next";
import { LOCALES } from "lib/i18n/constants";
import { pathFor, publishedRoutes } from "lib/i18n/routes";
import { SITE_URL } from "lib/content/site";

export default function sitemap(): MetadataRoute.Sitemap {
	// Legal pages stay out until their text exists (OQ-005).
	return publishedRoutes()
		.filter((route) => !route.startsWith("legal:"))
		.flatMap((route) => {
			const languages = Object.fromEntries(LOCALES.map((l) => [l, `${SITE_URL}${pathFor(route, l)}`]));
			return LOCALES.map((locale) => ({ url: languages[locale]!, alternates: { languages } }));
		});
}
