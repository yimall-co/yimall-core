import type { NextConfig } from "next";
import createNextIntlPlugin from "next-intl/plugin";

const nextConfig: NextConfig = {
	reactStrictMode: true,
	poweredByHeader: false,
	devIndicators: false,
	turbopack: { root: import.meta.dirname },
};

export default createNextIntlPlugin("./src/lib/i18n/request.ts")(nextConfig);
