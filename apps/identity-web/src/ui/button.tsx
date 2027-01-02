import type { ComponentProps } from "react";
import { cn } from "./cn";

const base =
	"inline-flex items-center justify-center gap-2 rounded-full text-center font-semibold no-underline select-none transition-[transform,background-color] duration-(--duration-feedback) ease-out active:scale-97 motion-reduce:active:scale-100 disabled:opacity-60 disabled:active:scale-100";
const variants = {
	solid: "min-h-13 px-6 text-[15px] bg-primary text-neutral hover:bg-secondary",
	/** The single most important action of a screen. */
	accent: "min-h-13 px-6 text-[15px] bg-tertiary text-primary",
	soft: "min-h-13 px-6 text-[15px] bg-neutral text-primary hover:bg-outline-subtle",
	danger: "min-h-13 px-6 text-[15px] bg-error text-raised",
	quiet: "min-h-11 px-2.5 text-sm text-secondary hover:bg-outline-subtle",
};
export type Variant = keyof typeof variants;

export const buttonClass = (variant: Variant = "solid", className?: string) => cn(base, variants[variant], className);

export function Button({ variant, className, type = "button", ...props }: ComponentProps<"button"> & { variant?: Variant }) {
	return <button type={type} className={buttonClass(variant, className)} {...props} />;
}
