import type { Metadata } from "next";
import { getDictionary, type Dictionary } from "@/content";
import { LOCALES, type Locale } from "@/content/locales";
import { pathFor, type RouteKey } from "@/content/routes";

/** Title, description, canonical, reciprocal `hreflang` and social card (FR-032, 033, 036). */
export function pageMetadata(
	locale: Locale,
	route: RouteKey,
	page: Exclude<keyof Dictionary["meta"], "socialImageAlt">,
	{ index = true }: { index?: boolean } = {},
): Metadata {
	const { meta } = getDictionary(locale);
	const { title, description } = meta[page];
	const url = pathFor(route, locale);
	const image = { url: "/social-image.png", width: 1200, height: 630, alt: meta.socialImageAlt };
	return {
		title,
		description,
		alternates: {
			canonical: url,
			languages: {
				...Object.fromEntries(LOCALES.map((l) => [l, pathFor(route, l)])),
				"x-default": pathFor(route, "es"),
			},
		},
		openGraph: { type: "website", siteName: "Yimall", title, description, url, locale, images: [image] },
		twitter: { card: "summary_large_image", title, description, images: [image] },
		...(index ? {} : { robots: { index: false, follow: true } }),
	};
}
