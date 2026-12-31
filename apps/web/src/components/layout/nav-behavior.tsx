"use client";

import { useEffect } from "react";

/**
 * Keeps the rules that depend on what is on screen (WEB-ADR-013): mango on one
 * element at a time, no glass over glass, and the mobile action bar only between
 * the hero and the contact form.
 */
export function NavBehavior() {
	useEffect(() => {
		let queued = 0;
		const overlaps = (a: DOMRect, b: DOMRect) =>
			a.width > 0 && b.width > 0 && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
		const check = () => {
			queued = 0;
			const view = new DOMRect(0, 0, innerWidth, innerHeight);
			const accentInView = [...document.querySelectorAll("main .btn-accent, main .build[data-sent='true']")].some((el) =>
				overlaps(el.getBoundingClientRect(), view),
			);
			document.querySelectorAll("[data-nav-cta]").forEach((el) => el.classList.toggle("btn-accent", !accentInView));

			const panes = [...document.querySelectorAll(".pane")].map((p) => p.getBoundingClientRect());
			document.querySelectorAll<HTMLElement>(".nav.glass, .actionbar.glass").forEach((nav) => {
				const box = nav.getBoundingClientRect();
				nav.dataset.solid = String(panes.some((p) => overlaps(p, box)));
			});

			const bar = document.querySelector<HTMLElement>(".actionbar");
			if (bar) {
				const middle = new DOMRect(0, innerHeight * 0.25, innerWidth, innerHeight * 0.5);
				const ends = [document.querySelector("main > section"), document.querySelector("#contacto")];
				bar.dataset.hidden = String(ends.some((el) => el && overlaps(el.getBoundingClientRect(), middle)));
			}
		};
		const queue = () => {
			queued ||= requestAnimationFrame(check);
		};
		addEventListener("scroll", queue, { passive: true });
		addEventListener("resize", queue);
		const stepper = document.querySelector("#contacto");
		const observer = new MutationObserver(queue);
		if (stepper) observer.observe(stepper, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-sent", "data-current"] });
		check();
		return () => {
			removeEventListener("scroll", queue);
			removeEventListener("resize", queue);
			observer.disconnect();
			cancelAnimationFrame(queued);
		};
	}, []);
	return null;
}
