import { setRequestLocale } from "next-intl/server";
import { isLocale, type Locale } from "lib/i18n/constants";
import { DEVICES, type Device } from "./device";

export type PageParams = { params: Promise<{ locale: string; device: string }> };

/**
 * The proxy only produces valid values, and `dynamicParams = false` rejects the
 * rest. Also tells next-intl the locale, which keeps the page static.
 */
export async function readParams({ params }: PageParams): Promise<{ locale: Locale; device: Device }> {
	const { locale, device } = await params;
	if (!isLocale(locale) || !(DEVICES as readonly string[]).includes(device)) throw new Error("Unknown variant");
	setRequestLocale(locale);
	return { locale, device: device as Device };
}
