import { type NextRequest, NextResponse } from "next/server";
import { DEFAULT_LOCALE } from "@/content/locales";
import { resolvePath } from "@/content/routes";
import { detectDevice } from "@/lib/device";

/** Rewrites each public URL to its prerendered variant without changing it (WEB-ADR-002, 003). */
export function proxy(request: NextRequest) {
	const { pathname } = request.nextUrl;
	const match = resolvePath(pathname);
	const locale = match?.locale ?? (pathname === "/en" || pathname.startsWith("/en/") ? "en" : DEFAULT_LOCALE);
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
