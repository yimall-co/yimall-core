export const SERVICE_IDS = ["software", "content", "marketing"] as const;
export type ServiceId = (typeof SERVICE_IDS)[number];
/** The entry offer needs the three lines at once (FR-061). */
export const CONTACT_OPTIONS = ["launch", ...SERVICE_IDS] as const;
export type ContactOption = (typeof CONTACT_OPTIONS)[number];

export const isServiceId = (value: string): value is ServiceId => (SERVICE_IDS as readonly string[]).includes(value);
export const isContactOption = (value: string): value is ContactOption =>
	(CONTACT_OPTIONS as readonly string[]).includes(value);
