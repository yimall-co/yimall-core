import { request } from "../lib/api";
import { codeOf } from "../ui/problem";

export type Application = { client_id: string; name: string | null; since: string; permissions: string[] };
export type OwnAccount = {
	csrf_token: string;
	email: string;
	pending_email: string | null;
	given_name: string;
	family_name: string;
	birth_date: string;
	alias: string | null;
	phone: string | null;
	is_administrator: boolean;
	/** `null`: they cannot be read now (FR-052). */
	applications: { items: Application[]; has_more: boolean } | null;
};

export const readAccount = () => request("GET", "/accounts/me") as unknown as Promise<OwnAccount>;
export const readSensitive = () => request("GET", "/accounts/me/sensitive") as unknown as Promise<{ deletion_due_at: string }>;

/** Goes through the sign-in of the engine and comes back to that screen (FR-044, FR-047). */
export const signIn = (target: string, recent = false) => window.location.assign(`/accounts/sign-in?${new URLSearchParams({ target, ...(recent ? { recent: "true" } : {}) })}`);

export const isSignedOut = (error: unknown) => codeOf(error) === "unauthenticated";
export const isStale = (error: unknown) => codeOf(error) === "insufficient_user_authentication";

const day = new Intl.DateTimeFormat("es-CO", { day: "numeric", month: "long", year: "numeric" });
export const longDay = (instant: string) => day.format(new Date(instant));
