import { caseStudies, publishedCases } from "lib/content/cases";
import { LOCALES, type Locale } from "./constants";
import { SERVICE_IDS, type ServiceId } from "lib/content/services";

export type LegalDoc = "privacy" | "terms";
export type RouteKey = "home" | `service:${ServiceId}` | `case:${string}` | `legal:${LegalDoc}`;

type Route = { internal: string; path: Record<Locale, string> };

const SERVICE_PATHS: Record<ServiceId, Record<Locale, string>> = {
	software: { es: "/servicios/software", en: "/en/services/software" },
	content: { es: "/servicios/contenido-y-video", en: "/en/services/content-and-video" },
	marketing: { es: "/servicios/marketing", en: "/en/services/marketing" },
};

/** Single source for public URLs: the proxy, the links, `hreflang` and the sitemap read it. */
const routes = new Map<RouteKey, Route>([
	["home", { internal: "", path: { es: "/", en: "/en" } }],
	...SERVICE_IDS.map((id): [RouteKey, Route] => [`service:${id}`, { internal: `services/${id}`, path: SERVICE_PATHS[id] }]),
	...publishedCases(caseStudies).map((c): [RouteKey, Route] => [
		`case:${c.id}`,
		{ internal: `work/${c.id}`, path: { es: `/trabajo/${c.slug.es}`, en: `/en/work/${c.slug.en}` } },
	]),
	["legal:privacy", { internal: "legal/privacy", path: { es: "/legal/privacidad", en: "/en/legal/privacy" } }],
	["legal:terms", { internal: "legal/terms", path: { es: "/legal/terminos", en: "/en/legal/terms" } }],
]);

const byPath = new Map(
	[...routes.values()].flatMap((route) =>
		LOCALES.map((locale) => [route.path[locale], { locale, internal: route.internal }] as const),
	),
);

export const publishedRoutes = () => [...routes.keys()];

export function pathFor(key: RouteKey, locale: Locale): string {
	const route = routes.get(key);
	if (!route) throw new Error(`Unpublished route: ${key}`);
	return route.path[locale];
}

export const resolvePath = (pathname: string) => byPath.get(pathname) ?? null;
