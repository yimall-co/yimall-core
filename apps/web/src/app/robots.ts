import type { MetadataRoute } from "next";
import { SITE_URL } from "lib/content/site";

export default function robots(): MetadataRoute.Robots {
	// Previews are never indexed (WEB-ADR-008).
	const preview = Boolean(process.env.VERCEL_ENV) && process.env.VERCEL_ENV !== "production";
	return preview
		? { rules: { userAgent: "*", disallow: "/" } }
		: { rules: { userAgent: "*", allow: "/" }, sitemap: `${SITE_URL}/sitemap.xml` };
}
