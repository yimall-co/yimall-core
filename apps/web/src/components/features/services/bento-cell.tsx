"use client";

import { useInView } from "motion/react";
import * as m from "motion/react-m";
import Link from "next/link";
import { type PointerEvent, type ReactNode, useEffect, useRef, useSyncExternalStore } from "react";
import { cn } from "lib/cn";
import { getPreference, usePreference } from "shared/hooks/use-preference";

const never = () => () => {};
/** Entrances happen once per visit, also across a language switch (DESIGN.md). */
const seen = new Set<string>();

/**
 * One bento cell. Its demo pieces arrive once and lock into place, a soft light
 * follows the cursor and the mesh only moves on screen. Without JavaScript the
 * cell already shows the final state.
 */
type Props = {
	/** Same in every language. */
	id: string;
	href: string;
	/** Place in the grid. */
	className?: string;
	/** Skin, shape and padding of the card itself. */
	cellClassName?: string;
	mesh?: boolean;
	children: ReactNode;
};

export function BentoCell({ id, href, className, cellClassName, mesh, children }: Props) {
	const ref = useRef<HTMLDivElement>(null);
	const visible = useInView(ref);
	const inView = useInView(ref, { amount: 0.35, once: true });
	const arrived = inView || seen.has(id);
	const hydrated = useSyncExternalStore(never, () => true, () => false);
	const motion = usePreference("motion");

	useEffect(() => {
		if (inView) seen.add(id);
	}, [id, inView]);

	const light = (event: PointerEvent<HTMLElement>) => {
		if (!getPreference("motion")) return;
		const box = event.currentTarget.getBoundingClientRect();
		event.currentTarget.style.setProperty("--x", `${event.clientX - box.left}px`);
		event.currentTarget.style.setProperty("--y", `${event.clientY - box.top}px`);
	};

	return (
		<m.div ref={ref} className={cn("grid", className)} initial={false} animate={hydrated && motion && !arrived ? "apart" : "locked"}>
			<Link
				href={href}
				onPointerMove={light}
				data-cell
				className={cn(
					"group/cell relative flex min-h-70 flex-col overflow-hidden bg-raised text-primary shadow-soft transition-transform duration-(--duration-feedback) active:scale-98",
					cellClassName,
				)}
			>
				{mesh && (
					<span aria-hidden className={cn("grain absolute inset-0 z-0", visible && motion && "*:[animation-play-state:running]")}>
						<span className="absolute -inset-1/4 animate-drift bg-[radial-gradient(38%_42%_at_74%_34%,color-mix(in_srgb,var(--color-outline)_95%,transparent),transparent_72%),radial-gradient(40%_46%_at_30%_78%,var(--color-secondary),transparent_74%)] [animation-play-state:paused]" />
					</span>
				)}
				<span aria-hidden className="pointer-events-none absolute inset-0 z-0 bg-[radial-gradient(260px_circle_at_var(--x,50%)_var(--y,50%),var(--glow),transparent)] opacity-0 transition-opacity duration-(--duration-transition) group-hover/cell:opacity-100 still:hidden" />
				{children}
			</Link>
		</m.div>
	);
}
