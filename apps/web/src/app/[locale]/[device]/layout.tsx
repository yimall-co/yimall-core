import { Analytics } from "@vercel/analytics/next";
import { SpeedInsights } from "@vercel/speed-insights/next";
import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import { NextIntlClientProvider } from "next-intl";
import { INIT_SCRIPT } from "features/preferences/init-script";
import BaseLayout from "layouts/base";
import { InlineScript } from "ui/inline-script";
import { SITE_URL } from "lib/content/site";
import { DEVICES } from "lib/device";
import { LOCALES } from "lib/i18n/constants";
import { type PageParams, readParams } from "lib/params";
import "app/globals.css";

const montserrat = localFont({
	src: "../../../../public/fonts/montserrat-latin-wght.woff2",
	weight: "100 900",
	display: "swap",
	variable: "--font-montserrat",
});

export const dynamicParams = false;
export const generateStaticParams = () => LOCALES.flatMap((locale) => DEVICES.map((device) => ({ locale, device })));

export const metadata: Metadata = {
	metadataBase: new URL(SITE_URL),
	icons: {
		icon: [
			{ url: "/favicon.ico", sizes: "32x32" },
			{ url: "/favicon.svg", type: "image/svg+xml" },
		],
		apple: "/apple-touch-icon.png",
	},
	manifest: "/site.webmanifest",
};
export const viewport: Viewport = {
	viewportFit: "cover",
	themeColor: [
		{ media: "(prefers-color-scheme: light)", color: "#F5F1EB" },
		{ media: "(prefers-color-scheme: dark)", color: "#1C0832" },
	],
};

export default async function RootLayout({ children, params }: PageParams & { children: React.ReactNode }) {
	const { locale, device } = await readParams({ params });
	return (
		<html lang={locale} className={montserrat.variable} data-scroll-behavior="smooth" suppressHydrationWarning>
			<head>
				<InlineScript html={INIT_SCRIPT} />
			</head>
			<body data-device={device}>
				<NextIntlClientProvider>
					<BaseLayout device={device}>{children}</BaseLayout>
				</NextIntlClientProvider>
				<Analytics />
				<SpeedInsights />
			</body>
		</html>
	);
}
