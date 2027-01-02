import { type ComponentProps, type ReactNode, type Ref, useId, useState } from "react";
import { Button } from "./button";
import { cn } from "./cn";

const box = "flex min-h-14 items-center rounded-md border border-outline bg-raised focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-primary";
const bad = "border-2 border-error";

export function Alert({ children, id, className }: { children?: ReactNode; id?: string; className?: string }) {
	return (
		<div id={id} role="alert" className={className}>
			{children && (
				<p className="flex gap-2 text-sm font-semibold text-error">
					<span aria-hidden="true" className="mt-px grid size-4.5 flex-none place-items-center rounded-full bg-error text-xs text-raised">
						!
					</span>
					<span>{children}</span>
				</p>
			)}
		</div>
	);
}

type FieldProps = Omit<ComponentProps<"input">, "ref"> & { label: string; error?: string; trailing?: ReactNode; big?: boolean; ref?: Ref<HTMLInputElement> };

export function Field({ label, error, trailing, big, className, ...input }: FieldProps) {
	const id = useId();
	return (
		<div>
			<label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
				{label}
			</label>
			<div className={cn(box, error && bad)}>
				<input
					id={id}
					data-field=""
					aria-invalid={error ? true : undefined}
					aria-describedby={`${id}-error`}
					className={cn("h-13 min-w-0 flex-1 rounded-md bg-transparent px-4 outline-none", big ? "pl-7 text-center font-mono text-[28px] font-semibold tracking-[0.42em]" : "text-lg", className)}
					{...input}
				/>
				{trailing}
			</div>
			<Alert id={`${id}-error`} className="mt-2 empty:hidden">
				{error}
			</Alert>
		</div>
	);
}

/** Pasting and password managers work, and it can be shown (FR-018). */
export function PasswordField(props: Omit<FieldProps, "type" | "trailing">) {
	const [shown, setShown] = useState(false);
	return (
		<Field
			{...props}
			type={shown ? "text" : "password"}
			autoCapitalize="none"
			spellCheck={false}
			trailing={
				<Button variant="quiet" className="mr-1.5 flex-none" tabIndex={props.tabIndex} aria-label={shown ? "Ocultar la contraseña" : "Mostrar la contraseña"} onClick={() => setShown(!shown)}>
					{shown ? "Ocultar" : "Mostrar"}
				</Button>
			}
		/>
	);
}

export const CodeField = (props: Omit<FieldProps, "label" | "big">) => <Field label="Código de 6 dígitos" big inputMode="numeric" autoComplete="one-time-code" {...props} />;

type Options = readonly { value: string; text: string }[];

export function Choice({ label, options, invalid, ref, ...select }: Omit<ComponentProps<"select">, "ref"> & { label: string; options: Options; invalid?: boolean; ref?: Ref<HTMLSelectElement> }) {
	const id = useId();
	return (
		<div className="min-w-0">
			<label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
				{label}
			</label>
			<div className={cn(box, "relative", invalid && bad)}>
				<select id={id} ref={ref} data-field="" aria-invalid={invalid || undefined} className="h-13 w-full min-w-0 appearance-none truncate rounded-md bg-transparent pr-5 pl-2.5 outline-none sm:pr-9 sm:pl-3.5" {...select}>
					<option value="" hidden />
					{options.map(({ value, text }) => (
						<option key={value} value={value}>
							{text}
						</option>
					))}
				</select>
				<span aria-hidden="true" className="pointer-events-none absolute right-2.5 size-2 -translate-y-0.5 rotate-45 border-r-2 border-b-2 border-secondary sm:right-4" />
			</div>
		</div>
	);
}

export function Check({ children, error, ...input }: ComponentProps<"input"> & { error?: string }) {
	const id = useId();
	return (
		<div>
			<label className="flex min-h-11 items-center gap-3 text-[15px]">
				<input type="checkbox" className="size-5.5 flex-none accent-primary" aria-invalid={error ? true : undefined} aria-describedby={`${id}-error`} {...input} />
				<span>{children}</span>
			</label>
			<Alert id={`${id}-error`} className="empty:hidden">
				{error}
			</Alert>
		</div>
	);
}
