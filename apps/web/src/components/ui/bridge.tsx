import { cn } from "lib/cn";

/** Three layers of one wave: each section pours into the next instead of being cut straight. */
const BACK = "M0 160V120C160 40 400 8 680 64S1100 112 1440 16V160Z";
const MIDDLE = "M0 160V72C200 72 360 112 600 96S960 16 1200 40S1400 104 1440 104V160Z";
const FRONT = "M0 160V96C240 96 320 40 560 40S920 128 1160 128S1360 72 1440 64V160Z";

/**
 * Sits between two sections and rises over the padding of the one above, never
 * over its content. Every section rests on the canvas of the theme.
 */
export function Bridge({ flip }: { flip?: boolean }) {
	return (
		<div data-bridge aria-hidden="true" className="pointer-events-none relative z-2 h-0">
			<svg viewBox="0 0 1440 160" preserveAspectRatio="none" className={cn("absolute -bottom-px left-0 h-14 w-full sm:h-22 lg:h-32", flip && "-scale-x-100")}>
				<path d={BACK} className="fill-wave-back" />
				<path d={MIDDLE} className="fill-wave-mid" />
				<path d={FRONT} className="fill-canvas" />
			</svg>
		</div>
	);
}

/**
 * Ribbons behind a light section. They enter from one bridge and leave towards
 * the next, so the page reads as one continuous surface.
 */
export function Flow({ flip }: { flip?: boolean }) {
	return (
		<svg
			viewBox="0 0 1440 800"
			preserveAspectRatio="none"
			aria-hidden="true"
			className={cn("pointer-events-none absolute inset-0 -z-1 size-full fill-none mask-t-from-75%", flip && "-scale-x-100")}
		>
			<path d="M1440 0C1120 130 1280 340 900 410S240 440 200 620S80 760 0 800" className="stroke-wave-mid" strokeWidth="96" />
			<path d="M1440 110C1210 210 1330 430 960 505S420 530 350 700S240 780 190 800" className="stroke-outline/25" strokeWidth="2" vectorEffect="non-scaling-stroke" />
			<path d="M1300 0C1000 100 1120 290 760 345S140 380 0 560" className="stroke-outline/20" strokeWidth="2" vectorEffect="non-scaling-stroke" />
		</svg>
	);
}
