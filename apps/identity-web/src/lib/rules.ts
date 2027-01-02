import * as z from "zod/mini";

export const email = z.string().check(z.trim(), z.regex(/^\S+@\S+\.\S+$/, "Escribe un correo como nombre@ejemplo.com."));
export const filled = (message: string) => z.string().check(z.trim(), z.minLength(1, message));
/** «123 456», as some apps and e-mails show it, is fine. */
export const digitsOf = (value: string) => value.replace(/\s/g, "");
export const code = z.string().check(z.refine((v) => /^\d{6}$/.test(digitsOf(v)), "Escribe los 6 dígitos."));

/** The policy of BR-010 of `authentication`, by the names its engine uses. It only helps: the engine decides. */
export const PASSWORD_RULES = [
	["length", "De 8 a 64 caracteres", (v: string) => [...v].length >= 8 && [...v].length <= 64],
	["missing_uppercase", "Una mayúscula", (v: string) => /\p{Lu}/u.test(v)],
	["missing_lowercase", "Una minúscula", (v: string) => /\p{Ll}/u.test(v)],
	["missing_digit", "Un número", (v: string) => /\d/.test(v)],
	["missing_symbol", "Un símbolo", (v: string) => /[^\p{L}\d\s]/u.test(v)],
] as const;

export const LEAKED = "Esta contraseña aparece en filtraciones conocidas. Elige otra.";
export const INCOMPLETE = "Todavía no cumple todas las reglas.";
export const newPassword = z.string().check(z.refine((v) => PASSWORD_RULES.every(([, , ok]) => ok(v)), INCOMPLETE));
/** What to say when the engine refuses a new password. */
export function passwordMessage(rules: string[]): string {
	if (rules.includes("leaked")) return LEAKED;
	const names = PASSWORD_RULES.filter(([rule]) => rules.includes(rule)).map(([, text]) => text.toLowerCase());
	return names.length ? `Le falta: ${names.join(", ")}.` : INCOMPLETE;
}

const FIELD_RULES: Record<string, string> = {
	required: "Escribe este dato.",
	too_short: "Es demasiado corto.",
	too_long: "Es demasiado largo.",
	invalid_format: "Revisa el formato.",
	underage: "Debes tener 18 años cumplidos.",
	taken: "Ya está en uso. Elige otro.",
	current: "Ya es el correo de tu cuenta.",
};
export const fieldMessage = (rule: string) => FIELD_RULES[rule] ?? "Revisa este dato.";

export const MONTHS = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"] as const;
export const ADULT_AGE = 18;

/** Days of a month. Without a year, February has 29: it may be a leap one (FR-070). */
export const daysIn = (month: string, year: string) => (month ? new Date(Number(year) || 2024, Number(month), 0).getDate() : 31);
export const isAdult = (day: string, month: string, year: string, today = new Date()) =>
	new Date(Number(year), Number(month) - 1, Number(day)) <= new Date(today.getFullYear() - ADULT_AGE, today.getMonth(), today.getDate());
export const isoDate = (day: string, month: string, year: string) => `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
export const longDate = (iso: string) => {
	const [year, month, day] = iso.split("-");
	return `${Number(day)} de ${MONTHS[Number(month) - 1]} de ${year}`;
};
