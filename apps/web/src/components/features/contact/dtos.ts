import type { ContactErrors, ContactValues } from "./schema";

export type SubmitResult = { status: "sent" } | { status: "failed" } | { status: "invalid"; errors: ContactErrors };

/** State of the form posted without JavaScript: it echoes what was written. */
export type FormState = { status: "idle" | SubmitResult["status"]; errors: ContactErrors; values: ContactValues };
