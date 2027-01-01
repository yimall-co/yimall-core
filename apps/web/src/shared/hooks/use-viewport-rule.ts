"use client";

import { useSyncExternalStore } from "react";

/** Re-evaluates a DOM rule on scroll, resize and content changes, once per frame. */
function subscribe(notify: () => void) {
	let frame = 0;
	const queue = () => {
		frame ||= requestAnimationFrame(() => {
			frame = 0;
			notify();
		});
	};
	const observer = new MutationObserver(queue);
	observer.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-sent", "data-current"] });
	addEventListener("scroll", queue, { passive: true });
	addEventListener("resize", queue);
	queue();
	return () => {
		observer.disconnect();
		removeEventListener("scroll", queue);
		removeEventListener("resize", queue);
		cancelAnimationFrame(frame);
	};
}

export const useViewportRule = (rule: () => boolean, serverValue: boolean) =>
	useSyncExternalStore(subscribe, rule, () => serverValue);

const overlaps = (a: DOMRect, b: DOMRect) =>
	a.width > 0 && b.width > 0 && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;

export const anyOverlaps = (selector: string, area: DOMRect) =>
	[...document.querySelectorAll(selector)].some((element) => overlaps(element.getBoundingClientRect(), area));
export const viewportBand = (from: number, to: number) => new DOMRect(0, innerHeight * from, innerWidth, innerHeight * (to - from));
