import en from "messages/en.json";
import es from "messages/es.json";
import type { Locale } from "./constants";

/** The repository copy of every language: a new one is registered here. */
export const LOCAL_MESSAGES = { es, en } satisfies Record<Locale, unknown>;
