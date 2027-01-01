"use client";

import * as m from "motion/react-m";
import { ARCH, BASE, BLOCK } from "components/ui/logo/shapes";
import { cn } from "lib/cn";
import { DURATION, EASE } from "lib/motion";

/** The pieces come closer with each answer and lock when the message is sent (FR-055). */
export function BuildSymbol({ step, total, sent, className }: { step: number; total: number; sent: boolean; className?: string }) {
	const gap = sent ? 0 : (total + 1 - step) / total;
	const transition = { duration: DURATION.converge, ease: EASE };
	return (
		<svg className={cn("overflow-visible", className)} viewBox="-420 -420 2270 2900" aria-hidden="true" data-build data-sent={sent}>
			{/* Base and arch open away from the center block, so the pieces never overlap. */}
			<m.path d={BASE} initial={false} animate={{ x: -400 * gap, y: 200 * gap }} transition={transition} />
			<path d={BLOCK} className={cn("transition-[fill] duration-(--duration-transition)", sent && "fill-tertiary")} />
			<m.path d={ARCH} initial={false} animate={{ x: 400 * gap, y: -200 * gap }} transition={transition} />
		</svg>
	);
}
