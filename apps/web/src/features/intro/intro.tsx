"use client";

import { ArrowRight } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import logo from "../../../public/brand/logo-horizontal-warm-white.svg";
import { sound } from "@/features/preferences/sound";
import { getPreference, storeValue, subscribe } from "@/features/preferences/store";
import { type ToggleLabels, Toggles } from "@/features/preferences/toggles";
import { REPLAY_EVENT } from "./replay-intro";

/** How long the hero may be held while Three.js arrives; after that the intro is skipped. */
const BUDGET_MS = 800;

const load = async () => {
	const [scene, svg] = await Promise.all([import("./scene"), fetch(logo.src).then((r) => r.text())]);
	return { ...scene, svg };
};

export function Intro({ labels }: { labels: ToggleLabels & { skip: string } }) {
	const [playing, setPlaying] = useState(false);
	const end = useRef<() => void>(() => {});

	useEffect(() => {
		const root = document.documentElement;
		let disposed = false;
		let running = false;

		const play = async (deadline?: number) => {
			if (running || !getPreference("motion")) return root.classList.remove("intro-wait");
			running = true;
			const loaded = await Promise.race([
				load().catch(() => null),
				...(deadline === undefined ? [] : [new Promise<null>((r) => setTimeout(() => r(null), deadline))]),
			]);
			const mark = document.querySelector("[data-mark]");
			if (disposed || !loaded || !mark || !getPreference("motion")) {
				running = false;
				return root.classList.remove("intro-wait");
			}
			scrollTo({ top: 0, behavior: "instant" });
			const stop = loaded.startIntro({
				logo: loaded.svg,
				color: getComputedStyle(root).getPropertyValue("--color-neutral").trim(),
				target: mark.getBoundingClientRect(),
				onLand: sound.lock,
			});
			if (!stop) {
				running = false;
				return root.classList.remove("intro-wait");
			}

			const { hold, total } = loaded.TIMES;
			const easing = "cubic-bezier(0.22, 1, 0.36, 1)";
			const reveal = (el: Element, delay: number, rise = true) =>
				el.animate(
					[{ opacity: 0, transform: rise ? "translateY(16px)" : "none" }, { opacity: 1, transform: "none" }],
					{ duration: 400, delay, easing, fill: "backwards" },
				);
			const animations = [
				...[...document.querySelectorAll(".hero [data-intro]")].map((el, i) => reveal(el, hold + 120 + i * 50)),
				...[...document.querySelectorAll("header .nav, header .topbar")].map((el) => reveal(el, hold + 200, false)),
			];
			root.classList.add("intro-playing");
			root.classList.remove("intro-wait");
			setPlaying(true);

			const finish = () => {
				if (!running) return;
				running = false;
				clearTimeout(timer);
				stop();
				animations.forEach((a) => a.finish());
				root.classList.remove("intro-playing");
				storeValue("yimall-intro", "seen");
				setPlaying(false);
			};
			// A timer, not a frame callback: it also ends in a background tab.
			const timer = setTimeout(finish, total);
			end.current = finish;
		};

		// Any intent to use the page ends the intro; the sound switch does not.
		const interrupt = (event: Event) => {
			if (!(event.target as Element | null)?.closest?.(".introbar [data-pref]")) end.current();
		};
		const events = ["pointerdown", "keydown", "wheel", "touchmove"] as const;
		events.forEach((name) => addEventListener(name, interrupt, { passive: true }));
		const replay = () => void play();
		addEventListener(REPLAY_EVENT, replay);
		const unsubscribe = subscribe(() => {
			if (!getPreference("motion")) end.current();
		});
		if (root.classList.contains("intro-wait")) void play(BUDGET_MS);

		return () => {
			disposed = true;
			end.current();
			unsubscribe();
			removeEventListener(REPLAY_EVENT, replay);
			events.forEach((name) => removeEventListener(name, interrupt));
		};
	}, []);

	if (!playing) return null;
	return (
		<div className="introbar">
			<Toggles labels={labels} />
			<button type="button" className="btn btn-soft btn-trailing" onClick={() => end.current()}>
				{labels.skip}
				<span className="leaf">
					<ArrowRight aria-hidden size={18} />
				</span>
			</button>
		</div>
	);
}
