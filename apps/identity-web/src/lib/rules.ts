import * as z from "zod/mini";
import { i18n } from "../i18n";

/** Read when it is needed, in the language of that moment. */
type Message = () => string;

export const email = z.string().check(z.trim(), z.regex(/^\S+@\S+\.\S+$/, { error: () => i18n.t("validation.email") }));
export const filled = (message: Message) => z.string().check(z.trim(), z.minLength(1, { error: message }));
/** «123 456», as some apps and e-mails show it, is fine. */
export const digitsOf = (value: string) => value.replace(/\s/g, "");
export const code = z.string().check(z.refine((v) => /^\d{6}$/.test(digitsOf(v)), { error: () => i18n.t("validation.code") }));

/** The policy of BR-010 of `authentication`, by the names its engine uses. It only helps: the engine decides. */
export const PASSWORD_RULES = [
	["length", (v: string) => [...v].length >= 8 && [...v].length <= 64],
	["missing_uppercase", (v: string) => /\p{Lu}/u.test(v)],
	["missing_lowercase", (v: string) => /\p{Ll}/u.test(v)],
	["missing_digit", (v: string) => /\d/.test(v)],
	["missing_symbol", (v: string) => /[^\p{L}\d\s]/u.test(v)],
] as const;

export const newPassword = z.string().check(z.refine((v) => PASSWORD_RULES.every(([, ok]) => ok(v)), { error: () => i18n.t("password.incomplete") }));
/** What to say when the engine refuses a new password. */
export function passwordMessage(rules: string[]): string {
	if (rules.includes("leaked")) return i18n.t("password.leaked");
	const names = PASSWORD_RULES.filter(([rule]) => rules.includes(rule)).map(([rule]) => i18n.t(`password.missingRules.${rule}`));
	return names.length ? i18n.t("password.missing", { rules: names.join(", ") }) : i18n.t("password.incomplete");
}

const FIELD_RULES = ["required", "too_short", "too_long", "invalid_format", "underage", "taken", "current"] as const;
/** What to say of a rule of the engine; one that this version does not know has a general message. */
export const fieldMessage = (rule: string) => i18n.t(`rules.${FIELD_RULES.find((known) => known === rule) ?? "other"}`, { age: ADULT_AGE });

export const ADULT_AGE = 18;

/** Days of a month. Without a year, February has 29: it may be a leap one (FR-070). */
export const daysIn = (month: string, year: string) => (month ? new Date(Number(year) || 2024, Number(month), 0).getDate() : 31);
export const isAdult = (day: string, month: string, year: string, today = new Date()) =>
	new Date(Number(year), Number(month) - 1, Number(day)) <= new Date(today.getFullYear() - ADULT_AGE, today.getMonth(), today.getDate());
export const isoDate = (day: string, month: string, year: string) => `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
