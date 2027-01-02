import { OTPField } from "@base-ui/react/otp-field";
import { useId } from "react";
import { type Control, type FieldValues, type Path, useController } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { cn } from "./cn";
import { Alert } from "./field";

const LENGTH = 6;

/** One box per digit; anything else is not taken. Pasting and the code that the phone suggests fill them all (FR-077). */
export function CodeField<T extends FieldValues>({ control, name, onEdit, error }: { control: Control<T>; name: Path<T>; onEdit: () => void; error?: string }) {
	const { t } = useTranslation();
	const id = useId();
	const { field } = useController({ control, name });
	const value = String(field.value ?? "");
	/** The first empty box: what is typed goes on from there. */
	const next = Math.min(value.length, LENGTH - 1);
	return (
		<div>
			<label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
				{t("fields.code")}
			</label>
			<OTPField.Root
				id={id}
				length={LENGTH}
				value={value}
				onValueChange={(typed) => {
					field.onChange(typed);
					onEdit();
				}}
				aria-describedby={`${id}-error`}
				className="grid grid-cols-6 gap-2"
			>
				{Array.from({ length: LENGTH }, (_, i) => (
					<OTPField.Input
						key={i}
						ref={i === next ? field.ref : undefined}
						data-field={i === next ? "" : undefined}
						data-digit=""
						aria-label={i === 0 ? undefined : t("fields.digit", { position: i + 1, total: LENGTH })}
						aria-invalid={error ? true : undefined}
						className={cn("h-14 w-full min-w-0 rounded-md border bg-raised text-center font-mono text-2xl font-semibold focus:outline-2 focus:outline-offset-2 focus:outline-primary", error ? "border-2 border-error" : "border-outline")}
					/>
				))}
			</OTPField.Root>
			<Alert id={`${id}-error`} className="mt-2 empty:hidden">
				{error}
			</Alert>
		</div>
	);
}
