"use client";

import * as m from "motion/react-m";
import { ARCH, BLOCK } from "components/ui/logo/shapes";
import type { ServiceId } from "lib/content/services";
import { cn } from "lib/cn";
import { DURATION, EASE } from "lib/motion";

/** A piece that travels in a straight line and locks into place (convergence). */
function Piece({ x = 0, y = 0, className }: { x?: number; y?: number; className?: string }) {
	return (
		<m.i
			className={cn("block", className)}
			variants={{
				apart: { x, y, opacity: 0, transition: { duration: 0 } },
				locked: { x: 0, y: 0, opacity: 1, transition: { duration: DURATION.converge, ease: EASE } },
			}}
		/>
	);
}

/** Abstract drawings of what each line delivers; they show no real work or data. */
export function Demo({ service, className }: { service: ServiceId; className?: string }) {
	if (service === "software")
		return (
			<span aria-hidden className={cn("pane flex h-54 gap-4 rounded-lg p-4", className)}>
				<span className="grid w-[22%] content-start gap-2.5">
					<Piece x={-60} className="h-3 w-[70%] rounded-full bg-neutral" />
					{[0, 1, 2].map((i) => (
						<Piece key={i} x={-60} className="h-3 rounded-full bg-neutral/40" />
					))}
				</span>
				<span className="grid flex-1 grid-rows-[28px_1fr] gap-3">
					<span className="flex justify-between">
						<Piece y={-40} className="h-7 w-[38%] rounded-sm bg-neutral/30" />
						<Piece y={-40} className="size-7 rounded-[30%_0_30%_0] bg-neutral" />
					</span>
					<span className="grid grid-cols-[2fr_1fr] grid-rows-2 gap-3">
						<Piece y={60} className="row-span-2 rounded-md bg-neutral" />
						<Piece y={90} className="rounded-md bg-on-primary-muted" />
						<Piece x={80} className="rounded-md bg-outline" />
					</span>
				</span>
			</span>
		);
	if (service === "content")
		return (
			<span aria-hidden className={cn("block w-46", className)}>
				<svg viewBox="518 727 395 395" className="w-30">
					<path d={BLOCK} className="fill-outline" />
					<path d="M673 855V995L793 925Z" className="fill-neutral stroke-neutral" strokeWidth="22" strokeLinejoin="round" />
				</svg>
				<span className="mt-4 grid grid-cols-[3fr_2fr_4fr] gap-1">
					<Piece x={-60} className="h-7 rounded-sm bg-on-primary-muted" />
					<Piece y={40} className="h-7 rounded-sm bg-neutral" />
					<Piece x={60} className="h-7 rounded-sm bg-outline" />
				</span>
			</span>
		);
	return (
		<span aria-hidden className={cn("relative block h-47.5 w-46", className)}>
			<svg viewBox="516 0 914 1510" className="absolute right-0 bottom-0 h-full">
				<path d={ARCH} className="fill-outline-subtle" />
			</svg>
			<span className="absolute right-6 bottom-4 left-0 grid gap-2 rounded-md bg-raised p-3 shadow-soft">
				<i className="block h-6 rounded-full border border-outline" />
				<Piece y={72} className="h-6 rounded-full bg-primary" />
				<i className="block h-3.5 rounded-full bg-outline-subtle" />
				<i className="block h-3.5 rounded-full bg-outline-subtle" />
			</span>
		</span>
	);
}
