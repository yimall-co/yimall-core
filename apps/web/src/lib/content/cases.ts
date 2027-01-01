import type { Locale } from "lib/i18n/constants";
import type { ServiceId } from "./services";

export type CaseStudy = {
	id: string;
	slug: Record<Locale, string>;
	/** A case is published only with real, authorized content in both languages (BR-007, BR-008). */
	published: boolean;
	ownProduct: boolean;
	services: ServiceId[];
	image: { src: string; width: number; height: number; alt: Record<Locale, string> };
	text: Record<Locale, { title: string; summary: string; problem: string; work: string; result: string }>;
};

// No real, authorized case yet (OQ-004). The section and its links stay hidden.
export const caseStudies: CaseStudy[] = [];

export const publishedCases = (all: CaseStudy[] = caseStudies) => all.filter((c) => c.published);
