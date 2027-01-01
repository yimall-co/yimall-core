import type { ContactValues } from "./schema";

type Draft = { values: Partial<ContactValues>; step: number };

/**
 * In memory only (WEB-ADR-009): answers survive a client-side navigation, such
 * as switching the language, and are gone with a reload.
 */
export const drafts = new Map<string, Draft>();
