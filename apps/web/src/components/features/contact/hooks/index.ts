"use client";

import { useMutation } from "@tanstack/react-query";
import { useActionState } from "react";
import { sendContact, sendContactForm } from "../actions";
import type { FormState } from "../dtos";
import type { ContactValues } from "../schema";

const EMPTY: ContactValues = { service: "", name: "", message: "", email: "", company: "", phone: "", consent: false };

/**
 * One result from two roads: the mutation once JavaScript runs, and the plain
 * form post before that (FR-056).
 */
export function useContactSubmit(defaultService = "") {
	const initial: FormState = { status: "idle", errors: {}, values: { ...EMPTY, service: defaultService } };
	const [posted, formAction] = useActionState(sendContactForm, initial);
	const mutation = useMutation({ mutationKey: ["contact"], mutationFn: sendContact });

	// A network error is a failed send too: the person keeps what was written (FR-024).
	const result = mutation.data ?? (mutation.isError ? { status: "failed" as const } : undefined);
	const status = result?.status ?? posted.status;
	const errors = result?.status === "invalid" ? result.errors : posted.errors;

	return { formAction, posted, status, errors, send: mutation.mutate, reset: mutation.reset, isPending: mutation.isPending };
}
