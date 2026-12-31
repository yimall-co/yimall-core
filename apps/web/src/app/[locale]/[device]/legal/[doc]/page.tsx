import type { Metadata } from "next";
import type { LegalDoc } from "@/content/routes";
import { notFound } from "next/navigation";
import { pageMetadata } from "@/lib/metadata";
import { type PageParams, readParams } from "@/lib/params";
import { loadPresentation } from "@/presentations";

type Props = PageParams & { params: Promise<{ doc: string }> };

export const dynamicParams = false;
export const generateStaticParams = () => [{ doc: "privacy" }, { doc: "terms" }];

async function read(props: Props) {
	const doc = (await props.params).doc as LegalDoc;
	if (doc !== "privacy" && doc !== "terms") notFound();
	return { ...(await readParams(props)), doc };
}

export async function generateMetadata(props: Props): Promise<Metadata> {
	const { locale, doc } = await read(props);
	// Not indexed until the legal text exists (OQ-005).
	return pageMetadata(locale, `legal:${doc}`, doc, { index: false });
}

export default async function LegalPage(props: Props) {
	const { locale, device, doc } = await read(props);
	const { Legal } = await loadPresentation(device);
	return <Legal locale={locale} doc={doc} />;
}
