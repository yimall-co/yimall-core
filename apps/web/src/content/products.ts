import type { Locale } from "./locales";

export type Product = {
	id: string;
	icon: { src: string; accent: string };
	text: Record<Locale, { name: string; description: string }>;
};

// No product has an approved name yet (FR-018).
export const products: Product[] = [];
