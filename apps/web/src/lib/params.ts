import { isLocale, type Locale } from "@/content/locales";
import { DEVICES, type Device } from "./device";

export type PageParams = { params: Promise<{ locale: string; device: string }> };

/** The proxy only produces valid values, and `dynamicParams = false` rejects the rest. */
export async function readParams({ params }: PageParams): Promise<{ locale: Locale; device: Device }> {
	const { locale, device } = await params;
	if (!isLocale(locale) || !(DEVICES as readonly string[]).includes(device)) throw new Error("Unknown variant");
	return { locale, device: device as Device };
}
