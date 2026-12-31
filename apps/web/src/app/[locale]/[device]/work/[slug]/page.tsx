import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { publishedCases } from "@/content/cases";
import { pathFor } from "@/content/routes";
import { SITE_URL } from "@/content/site";
import { type PageParams, readParams } from "@/lib/params";
import { loadPresentation } from "@/presentations";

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
	const { locale, device, study } = await read(props);
	const { CaseStudy } = await loadPresentation(device);
	return <CaseStudy locale={locale} study={study} />;
}
