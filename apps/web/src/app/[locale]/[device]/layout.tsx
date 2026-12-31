import { Analytics } from "@vercel/analytics/next";
import { SpeedInsights } from "@vercel/speed-insights/next";
import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import { LOCALES } from "@/content/locales";
import { SITE_URL } from "@/content/site";
import { INIT_SCRIPT } from "@/features/preferences/init-script";
import { DEVICES } from "@/lib/device";
import { type PageParams, readParams } from "@/lib/params";
import "@/app/globals.css";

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
export const viewport: Viewport = { themeColor: "#1C0832", viewportFit: "cover" };

export default async function RootLayout({ children, params }: PageParams & { children: React.ReactNode }) {
	const { locale, device } = await readParams({ params });
	return (
		<html lang={locale} className={montserrat.variable} data-scroll-behavior="smooth" suppressHydrationWarning>
			<head>
				<script dangerouslySetInnerHTML={{ __html: INIT_SCRIPT }} />
			</head>
			<body data-device={device}>
				{children}
				<Analytics />
				<SpeedInsights />
			</body>
		</html>
	);
}
