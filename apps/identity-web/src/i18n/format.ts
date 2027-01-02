import { region } from ".";

const LONG = { day: "numeric", month: "long", year: "numeric" } as const;

/** A date without time, as «1994-03-14». */
export const longDate = (iso: string) => new Intl.DateTimeFormat(region(), { ...LONG, timeZone: "UTC" }).format(new Date(`${iso}T00:00:00Z`));
export const longDay = (instant: string) => new Intl.DateTimeFormat(region(), LONG).format(new Date(instant));
export const timeOf = (epochSecs: number) => new Intl.DateTimeFormat(region(), { hour: "numeric", minute: "2-digit" }).format(epochSecs * 1000);
export const monthNames = () => {
	const month = new Intl.DateTimeFormat(region(), { month: "long", timeZone: "UTC" });
	return Array.from({ length: 12 }, (_, i) => month.format(Date.UTC(2024, i)));
};
