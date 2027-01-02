import { type DefaultValues, type FieldPath, type FieldValues, useForm } from "react-hook-form";
import type { ZodMiniType } from "zod/mini";

/**
 * A form checked one step at a time. Each schema covers only the fields of its
 * step; correcting a field removes its message at once.
 */
export function useStepForm<T extends FieldValues>(defaultValues: DefaultValues<T>) {
	const { register, setError, clearErrors, getValues, setValue, setFocus, control, formState } = useForm<T>({ defaultValues, shouldFocusError: false });
	type Name = FieldPath<T>;
	const errorOf = (name: Name): string | undefined => (formState.errors as Record<string, { message?: string } | undefined>)[name]?.message;
	/** Messages the engine or a schema gave; the first one receives the focus. */
	const fail = (issues: [Name, string][]) => {
		for (const [name, message] of issues) setError(name, { message });
		const first = issues[0]?.[0];
		if (first) setFocus(first);
	};
	return {
		control,
		getValues,
		setFocus,
		setValue,
		errorOf,
		fail,
		bind: (name: Name, group: Name[] = [name]) => register(name, { onChange: () => clearErrors(group) }),
		/** For `CodeField`, whose boxes are one value. */
		bindDigits: (name: Name) => ({ control, name, onEdit: () => clearErrors(name) }),
		check: (schema: ZodMiniType): boolean => {
			const result = schema.safeParse(getValues());
			if (result.success) return true;
			const seen = new Set<string>();
			fail(
				result.error.issues.flatMap(({ path, message }) => {
					const name = String(path[0]);
					return seen.has(name) ? [] : (seen.add(name), [[name as Name, message] as [Name, string]]);
				}),
			);
			return false;
		},
	};
}
