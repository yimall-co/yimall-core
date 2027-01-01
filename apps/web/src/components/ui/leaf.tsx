import type { ReactNode } from "react";
import { cn } from "lib/cn";

/** Icon inside the brand's distinctive shape: marks a secondary action. */
export function Leaf({ children, className }: { children: ReactNode; className?: string }) {
	return (
		<span
			className={cn(
				"grid size-7 flex-none place-items-center overflow-hidden rounded-[30%_0_30%_0] bg-ink text-canvas [&>svg]:transition-transform [&>svg]:duration-(--duration-transition) [&>svg]:ease-brand group-hover/button:[&>svg]:translate-x-0.75 group-hover/cell:[&>svg]:translate-x-0.75",
				className,
			)}
		>
			{children}
		</span>
	);
}
