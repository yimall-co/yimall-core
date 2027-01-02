import { type MutateOptions, type UseMutationOptions, useMutation } from "@tanstack/react-query";
import { useEffect, useRef } from "react";

/**
 * What the person sends. `isPending` reaches the screen a moment later, so two
 * quick presses would send twice: until the screen knows the answer, the next
 * one is dropped (FR-006).
 */
export function useSend<Data, Variables = void>(options: UseMutationOptions<Data, Error, Variables>) {
	const mutation = useMutation(options);
	const { isPending, submittedAt, status } = mutation;
	const sending = useRef(false);
	useEffect(() => {
		if (!isPending) sending.current = false;
	}, [isPending, submittedAt, status]);
	const mutate = (variables: Variables, outcome?: MutateOptions<Data, Error, Variables>) => {
		if (sending.current) return;
		sending.current = true;
		mutation.mutate(variables, outcome);
	};
	return { ...mutation, mutate };
}
