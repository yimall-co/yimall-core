"use client";

import * as m from "motion/react-m";
import { type ReactNode, useCallback, useRef } from "react";
import { button } from "components/ui/button";
import { cn } from "lib/cn";
import { anyOverlaps, useViewportRule, viewportBand } from "shared/hooks/use-viewport-rule";

/** Mango on one visible element at a time: the navigation takes it when no other accent is in view. */
export function NavCta({ href, children, className }: { href: string; children: ReactNode; className?: string }) {
	const free = useViewportRule(() => !anyOverlaps("main [data-accent], main [data-build][data-sent='true']", viewportBand(0, 1)), false);
	return (
		<a className={cn(button({ variant: free ? "accent" : "light" }), className)} data-nav-cta href={href}>
			{children}
		</a>
	);
}

/** Never glass on glass: the bar turns opaque while it crosses a glass cell (WEB-ADR-013). */
export function GlassNav({ className, children }: { className?: string; children: ReactNode }) {
	const ref = useRef<HTMLDivElement>(null);
	const solid = useViewportRule(
		useCallback(() => Boolean(ref.current) && anyOverlaps("main .pane", ref.current!.getBoundingClientRect()), []),
		false,
	);
	return (
		<div ref={ref} data-nav data-solid={solid} className={cn("glass text-ink data-[solid=true]:bg-canvas data-[solid=true]:backdrop-blur-none", className)}>
			{children}
		</div>
	);
}

/** Mobile action bar: only between the hero and the contact form, within thumb reach. */
export function ActionBar({ children }: { children: ReactNode }) {
	const hidden = useViewportRule(() => anyOverlaps("main > section[data-hero], main > section:first-child, #contacto", viewportBand(0.25, 0.75)), true);
	return (
		<m.div
			className="intro-playing:invisible fixed inset-x-3 bottom-[calc(12px+env(safe-area-inset-bottom))] z-20"
			initial={false}
			animate={hidden ? { y: "120%", opacity: 0, transitionEnd: { visibility: "hidden" } } : { y: 0, opacity: 1, visibility: "visible" }}
			style={{ visibility: "hidden" }}
		>
			<GlassNav className="flex gap-2 rounded-full p-2">{children}</GlassNav>
		</m.div>
	);
}
