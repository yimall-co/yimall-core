import { cn } from "./cn";
import { ARCH, BASE, BLOCK } from "./shapes";

const piece = "transition-[transform,fill] duration-(--duration-converge) ease-brand";

/** The pieces come closer with each step and lock at the end (FR-072). */
export function BuildSymbol({ progress, done, className }: { progress: number; done: boolean; className?: string }) {
	const gap = done ? 0 : 1 - progress;
	return (
		<svg viewBox="-420 -420 2270 2900" aria-hidden="true" data-done={done} className={cn("overflow-visible fill-ink", className)}>
			<path d={BASE} className={piece} style={{ transform: `translate(${-400 * gap}px, ${200 * gap}px)` }} />
			<path d={BLOCK} className={cn(piece, done && "fill-tertiary")} />
			<path d={ARCH} className={piece} style={{ transform: `translate(${400 * gap}px, ${-200 * gap}px)` }} />
		</svg>
	);
}

/** The distinctive element, large and cropped: decoration only. */
export const Element = ({ className }: { className?: string }) => (
	<svg viewBox="518 727 395 395" aria-hidden="true" className={className}>
		<path d={BLOCK} />
	</svg>
);

export const Isotype = ({ className }: { className?: string }) => (
	<svg viewBox="0 0 1430 2053.3" aria-hidden="true" className={className}>
		<path d={`${BASE}${BLOCK}${ARCH}`} />
	</svg>
);
