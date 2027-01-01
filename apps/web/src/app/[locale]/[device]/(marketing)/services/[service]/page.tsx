import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { publishedCases } from "lib/content/cases";
import { isServiceId, SERVICE_IDS } from "lib/content/services";
import { pageMetadata } from "lib/metadata";
import { type PageParams, readParams } from "lib/params";
import Service from "pages/service";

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
	const { service } = await read(props);
	return <Service service={service} cases={publishedCases()} />;
}
