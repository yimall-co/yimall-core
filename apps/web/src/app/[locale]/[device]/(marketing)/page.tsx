import type { Metadata } from "next";
import { publishedCases } from "lib/content/cases";
import { products } from "lib/content/products";
import { pageMetadata } from "lib/metadata";
import { type PageParams, readParams } from "lib/params";
import Marketing from "pages/marketing";

export async function generateMetadata(props: PageParams): Promise<Metadata> {
	const { locale } = await readParams(props);
	return pageMetadata(locale, "home", "home");
}

export default async function HomePage(props: PageParams) {
	await readParams(props);
	return <Marketing cases={publishedCases()} products={products} />;
}
