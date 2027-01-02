import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import common from "../locales/es/common.json";
import signin from "../locales/es/signin.json";

/** What every sign-in needs. The rest comes with its screens: `account.ts` and `consent.ts`. */
const resources = { es: { common, signin } } as const;
type Language = keyof typeof resources;

/** The texts are written in it, and it covers any text another language lacks. */
export const SOURCE_LANGUAGE = "es" satisfies Language;
export const LANGUAGES = Object.keys(resources) as Language[];
/** How each language writes dates and times. */
const REGIONS: Record<Language, string> = { es: "es-CO" };
export const region = () => REGIONS[i18n.language as Language] ?? REGIONS[SOURCE_LANGUAGE];

declare module "i18next" {
	interface CustomTypeOptions {
		defaultNS: "common";
		resources: (typeof resources)[typeof SOURCE_LANGUAGE] & { account: typeof import("../locales/es/account.json"); consent: typeof import("../locales/es/consent.json") };
	}
}

void i18n.use(initReactI18next).init({
	resources,
	// Only Spanish is shown (BR-005). What chooses the language is open in PROP-001.
	lng: SOURCE_LANGUAGE,
	fallbackLng: SOURCE_LANGUAGE,
	supportedLngs: LANGUAGES,
	ns: ["common", "signin", "account", "consent"],
	defaultNS: "common",
	// Everything is in the bundle: ready before the first render.
	initAsync: false,
	// React escapes what it renders.
	interpolation: { escapeValue: false },
	react: { useSuspense: false },
});

/** The texts of screens that load apart. The type asks for every language. */
export function addTexts(namespace: "account" | "consent", texts: Record<Language, object>) {
	for (const language of LANGUAGES) i18n.addResourceBundle(language, namespace, texts[language]);
}

export { i18n };
