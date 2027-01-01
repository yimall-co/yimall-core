import { type NextRequest, NextResponse } from "next/server";
import { detectDevice } from "lib/device";
import { DEFAULT_LOCALE, isLocale, LOCALE_COOKIE } from "lib/i18n/constants";
import { pathFor, resolvePath } from "lib/i18n/routes";

/** Rewrites each public URL to its prerendered variant without changing it (WEB-ADR-014, 015). */
export function proxy(request: NextRequest) {
	const { pathname } = request.nextUrl;

	// Only the root, and only for a language the person chose: never from the
	// browser language, and a shared link is always respected.
	const chosen = request.cookies.get(LOCALE_COOKIE)?.value ?? "";
	if (pathname === "/" && isLocale(chosen) && chosen !== DEFAULT_LOCALE) {
		const home = request.nextUrl.clone();
		home.pathname = pathFor("home", chosen);
		return NextResponse.redirect(home, { headers: { "Cache-Control": "no-store", Vary: "Cookie" } });
	}

	const match = resolvePath(pathname);
	// An unknown address still answers in the language of its prefix.
	const prefix = pathname.split("/")[1] ?? "";
	const locale = match?.locale ?? (isLocale(prefix) ? prefix : DEFAULT_LOCALE);
	const device = detectDevice(request.headers.get("user-agent"));

	const url = request.nextUrl.clone();
	url.pathname = `/${locale}/${device}/${match ? match.internal : "missing"}`.replace(/\/$/, "");

	const response = NextResponse.rewrite(url, match ? undefined : { status: 404 });
	response.headers.append("Vary", "User-Agent");
	return response;
}

export const config = {
	// Everything but build output and files with an extension.
	matcher: ["/((?!_next/|_vercel/|.*\\.[\\w]+$).*)"],
};
