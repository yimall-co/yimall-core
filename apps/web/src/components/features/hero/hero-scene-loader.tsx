"use client";

import { type ComponentType, useEffect, useRef, useState } from "react";
import { getPreference, subscribe, useResolvedTheme } from "shared/hooks/use-preference";

type Scene = ComponentType<{ onReady: () => void }>;

const supported = () => {
	const connection = (navigator as Navigator & { connection?: { saveData?: boolean } }).connection;
	if (connection?.saveData || !matchMedia("(hover: hover) and (pointer: fine)").matches) return false;
	const canvas = document.createElement("canvas");
	return Boolean(canvas.getContext("webgl2") ?? canvas.getContext("webgl"));
};

/**
 * Progressive enhancement over the static SVG (WEB-ADR-007): loaded after the
 * page is complete and the intro is over, so both scenes never run at once.
 */
export function HeroScene() {
	const holder = useRef<HTMLDivElement>(null);
	const [Scene, setScene] = useState<Scene | null>(null);
	// Textures are painted with the theme's colors: a new theme draws a new scene.
	const theme = useResolvedTheme();

	useEffect(() => {
		let cancelled = false;
		let requested = false;
		const root = document.documentElement;
		const art = holder.current?.parentElement;

		const start = () => {
			if (requested || !getPreference("motion") || root.matches(".intro-wait, .intro-playing")) return;
			if (document.readyState !== "complete" || !supported()) return;
			requested = true;
			const idle = window.requestIdleCallback ?? ((task: () => void) => setTimeout(task, 200));
			idle(() => {
				void import("./hero-scene").then((module) => {
					if (!cancelled) setScene(() => module.default);
				});
			});
		};
		const sync = () => {
			if (getPreference("motion")) start();
			else {
				requested = false;
				setScene(null);
				art?.removeAttribute("data-scene");
			}
		};

		const classes = new MutationObserver(start);
		classes.observe(root, { attributes: true, attributeFilter: ["class"] });
		const unsubscribe = subscribe(sync);
		addEventListener("load", start);
		start();
		return () => {
			cancelled = true;
			art?.removeAttribute("data-scene");
			classes.disconnect();
			unsubscribe();
			removeEventListener("load", start);
		};
	}, []);

	return (
		<div ref={holder} data-scene-holder className="absolute -inset-[8%] opacity-0 transition-opacity duration-(--duration-expand) ease-brand group-data-[scene=ready]/art:opacity-100" aria-hidden="true">
			{Scene && <Scene key={theme} onReady={() => holder.current?.parentElement?.setAttribute("data-scene", "ready")} />}
		</div>
	);
}
