import { cva, type VariantProps } from "class-variance-authority";

/** Accent > solid > soft (leaf icon) > quiet. Pills with instant press feedback. */
export const button = cva(
	"inline-flex min-h-12 cursor-pointer touch-manipulation select-none items-center justify-center gap-2.5 rounded-full px-6 text-center text-[15px] font-semibold leading-tight transition-[opacity,background-color,transform] duration-(--duration-feedback) ease-out hover:opacity-90 active:scale-97 aria-disabled:cursor-progress aria-disabled:opacity-70",
	{
		variants: {
			variant: {
				solid: "bg-primary text-neutral",
				accent: "bg-tertiary text-primary",
				// The inverse of the theme.
				light: "bg-ink text-canvas",
				soft: "group/button bg-ink/10 pr-5 pl-2.5 inset-ring inset-ring-ink/25 hover:bg-ink/15 hover:opacity-100",
				softLight: "group/button bg-neutral pr-5 pl-2.5 hover:bg-outline-subtle hover:opacity-100",
				quiet: "-ml-4 bg-transparent px-4 hover:bg-outline-subtle hover:opacity-100",
			},
			trailing: { true: "pr-2.5 pl-5" },
		},
		compoundVariants: [{ variant: ["soft", "softLight"], trailing: true, className: "pr-2.5 pl-5" }],
		defaultVariants: { variant: "solid" },
	},
);

export type ButtonVariants = VariantProps<typeof button>;
