import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { publishedCases } from "@/content/cases";
import { isServiceId, SERVICE_IDS } from "@/content/services";
import { pageMetadata } from "@/lib/metadata";
import { type PageParams, readParams } from "@/lib/params";
import { loadPresentation } from "@/presentations";

type Props = PageParams & { params: Promise<{ service: string }> };

export const dynamicParams = false;
export const generateStaticParams = () => SERVICE_IDS.map((service) => ({ service }));

async function read(props: Props) {
	const { service } = await props.params;
	if (!isServiceId(service)) notFound();
	return { ...(await readParams(props)), service };
}

export async function generateMetadata(props: Props): Promise<Metadata> {
	const { locale, service } = await read(props);
	return pageMetadata(locale, `service:${service}`, service);
}

export default async function ServicePage(props: Props) {
	const { locale, device, service } = await read(props);
	const { Service } = await loadPresentation(device);
	return <Service locale={locale} service={service} cases={publishedCases()} />;
}
