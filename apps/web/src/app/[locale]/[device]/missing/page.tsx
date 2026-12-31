import type { Metadata } from "next";
import { getDictionary } from "@/content";
import { type PageParams, readParams } from "@/lib/params";
import { loadPresentation } from "@/presentations";

export async function generateMetadata(props: PageParams): Promise<Metadata> {
	const { locale } = await readParams(props);
	return { ...getDictionary(locale).meta.notFound, robots: { index: false } };
}

/** Served by the proxy with status 404 for any unknown address (FR-038). */
export default async function MissingPage(props: PageParams) {
	const { locale, device } = await readParams(props);
	const { NotFound } = await loadPresentation(device);
	return <NotFound locale={locale} />;
}
