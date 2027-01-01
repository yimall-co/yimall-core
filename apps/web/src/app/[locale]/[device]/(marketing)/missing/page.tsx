import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";
import { type PageParams, readParams } from "lib/params";
import NotFound from "pages/not-found";

export async function generateMetadata(props: PageParams): Promise<Metadata> {
	const { locale } = await readParams(props);
	const t = await getTranslations({ locale, namespace: "meta.notFound" });
	return { title: t("title"), description: t("description"), robots: { index: false } };
}

/** Served by the proxy with status 404 for any unknown address (FR-038). */
export default async function MissingPage(props: PageParams) {
	await readParams(props);
	return <NotFound />;
}
