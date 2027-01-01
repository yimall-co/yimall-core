import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";
import { LOCALES, type Locale } from "lib/i18n/constants";
import { pathFor, type RouteKey } from "lib/i18n/routes";

export type MetaPage = "home" | "software" | "content" | "marketing" | "privacy" | "terms";

/** Title, description, canonical, reciprocal `hreflang` and social card (FR-032, 033, 036). */
export async function pageMetadata(locale: Locale, route: RouteKey, page: MetaPage, { index = true }: { index?: boolean } = {}): Promise<Metadata> {
	const t = await getTranslations({ locale, namespace: "meta" });
	const title = t(`${page}.title`);
	const description = t(`${page}.description`);
	const url = pathFor(route, locale);
	const image = { url: "/social-image.png", width: 1200, height: 630, alt: t("socialImageAlt") };
	return {
		title,
		description,
		alternates: {
			canonical: url,
			languages: { ...Object.fromEntries(LOCALES.map((l) => [l, pathFor(route, l)])), "x-default": pathFor(route, "es") },
		},
		openGraph: { type: "website", siteName: "Yimall", title, description, url, locale, images: [image] },
		twitter: { card: "summary_large_image", title, description, images: [image] },
		...(index ? {} : { robots: { index: false, follow: true } }),
	};
}
