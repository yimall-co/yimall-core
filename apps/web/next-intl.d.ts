import type { Locale } from "./src/lib/i18n/constants";
import type { Messages } from "./src/lib/i18n/types";

declare module "next-intl" {
	interface AppConfig {
		Locale: Locale;
		Messages: Messages;
	}
}
