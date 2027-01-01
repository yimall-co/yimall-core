import type { Metadata } from "next";
import { notFound } from "next/navigation";
import type { LegalDoc } from "lib/i18n/routes";
import { pageMetadata } from "lib/metadata";
import { type PageParams, readParams } from "lib/params";
import Legal from "pages/legal";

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
	const { doc } = await read(props);
	return <Legal doc={doc} />;
}
