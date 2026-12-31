import type { Metadata } from "next";
import { publishedCases } from "@/content/cases";
import { products } from "@/content/products";
import { pageMetadata } from "@/lib/metadata";
import { type PageParams, readParams } from "@/lib/params";
import { loadPresentation } from "@/presentations";

export async function generateMetadata(props: PageParams): Promise<Metadata> {
	const { locale } = await readParams(props);
	return pageMetadata(locale, "home", "home");
}

export default async function HomePage(props: PageParams) {
	const { locale, device } = await readParams(props);
	const { Home } = await loadPresentation(device);
	return <Home locale={locale} cases={publishedCases()} products={products} />;
}
