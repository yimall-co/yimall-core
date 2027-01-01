import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { publishedCases } from "lib/content/cases";
import { SITE_URL } from "lib/content/site";
import { pathFor } from "lib/i18n/routes";
import { type PageParams, readParams } from "lib/params";
import Case from "pages/case";

type Props = PageParams & { params: Promise<{ slug: string }> };

export const dynamicParams = false;
// Only published cases exist: a draft answers 404 (FR-016).
export const generateStaticParams = () => publishedCases().map((c) => ({ slug: c.id }));

async function read(props: Props) {
	const { slug } = await props.params;
	const study = publishedCases().find((c) => c.id === slug);
	if (!study) notFound();
	return { ...(await readParams(props)), study };
}

export async function generateMetadata(props: Props): Promise<Metadata> {
	const { locale, study } = await read(props);
	const { title, summary } = study.text[locale];
	const url = pathFor(`case:${study.id}`, locale);
	return {
		title: `${title} | Yimall`,
		description: summary,
		alternates: {
			canonical: url,
			languages: { es: pathFor(`case:${study.id}`, "es"), en: pathFor(`case:${study.id}`, "en"), "x-default": pathFor(`case:${study.id}`, "es") },
		},
		openGraph: { title, description: summary, url: `${SITE_URL}${url}`, images: [study.image.src] },
	};
}

export default async function CasePage(props: Props) {
	const { study } = await read(props);
	return <Case study={study} />;
}
