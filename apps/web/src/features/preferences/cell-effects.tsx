"use client";

import { useEffect } from "react";
import { getPreference } from "./store";

/**
 * Enhancements for the bento cells: cursor light, one-time arrival of the demo
 * pieces and mesh that only moves on screen. Without this, the page already
 * shows the final state.
 */
export function CellEffects() {
	useEffect(() => {
		const cells = [...document.querySelectorAll<HTMLElement>(".cell")];
		const fine = matchMedia("(hover: hover) and (pointer: fine)").matches;
		const move = (event: PointerEvent) => {
			if (!getPreference("motion")) return;
			const cell = event.currentTarget as HTMLElement;
			const box = cell.getBoundingClientRect();
			cell.style.setProperty("--x", `${event.clientX - box.left}px`);
			cell.style.setProperty("--y", `${event.clientY - box.top}px`);
		};
		if (fine) cells.forEach((cell) => cell.addEventListener("pointermove", move));

		const arrived = new WeakSet<Element>();
		const observer = new IntersectionObserver(
			(entries) => {
				for (const entry of entries) {
					const cell = entry.target as HTMLElement;
					cell.dataset.visible = String(entry.isIntersecting);
					if (entry.intersectionRatio >= 0.35) {
						cell.dataset.wait = "false";
						arrived.add(cell);
					}
				}
			},
			{ threshold: [0, 0.35] },
		);
		for (const cell of cells) {
			// Only cells still below the fold wait: nothing visible disappears.
			if (getPreference("motion") && cell.getBoundingClientRect().top > innerHeight) cell.dataset.wait = "true";
			observer.observe(cell);
		}
		return () => {
			cells.forEach((cell) => cell.removeEventListener("pointermove", move));
			observer.disconnect();
		};
	}, []);
	return null;
}
