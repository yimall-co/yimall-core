import { type RefObject, useId, useLayoutEffect, useRef, useState } from "react";
import bottom from "../assets/edge-bottom.png";
import left from "../assets/edge-left.png";
import right from "../assets/edge-right.png";
import top from "../assets/edge-top.png";

const EDGE = 20;
type Brands = { userAgentData?: { brands: { brand: string }[] } };
/** Only Chromium draws an SVG filter over the backdrop. */
const supported = () => Boolean((navigator as Brands).userAgentData?.brands.some(({ brand }) => brand === "Chromium"));

/**
 * Refraction at the edge of a glass surface. An enhancement: without it, or if
 * an image does not load, the surface is plain glass (IDW-ADR-003).
 */
export function useLiquid<T extends HTMLElement>(): [RefObject<T | null>, React.ReactNode] {
	const surface = useRef<T>(null);
	const id = useId().replace(/[^\w-]/g, "");
	const [size, setSize] = useState<{ w: number; h: number } | null>(null);

	useLayoutEffect(() => {
		const element = surface.current;
		if (!element || !supported()) return;
		element.style.setProperty("--liquid", `url(#${id})`);
		element.dataset.liquid = "";
		const observer = new ResizeObserver(() => setSize({ w: element.offsetWidth, h: element.offsetHeight }));
		observer.observe(element);
		return () => observer.disconnect();
	}, [id]);

	const filter = size && (
		<svg width="0" height="0" aria-hidden="true" className="absolute">
			<filter id={id} x="0" y="0" width={size.w} height={size.h} filterUnits="userSpaceOnUse" colorInterpolationFilters="sRGB">
				<feFlood floodColor="rgb(128,128,128)" result="still" />
				<feImage href={left} x={0} y={0} width={EDGE} height={size.h} preserveAspectRatio="none" result="left" />
				<feImage href={right} x={size.w - EDGE} y={0} width={EDGE} height={size.h} preserveAspectRatio="none" result="right" />
				<feImage href={top} x={EDGE} y={0} width={size.w - 2 * EDGE} height={EDGE} preserveAspectRatio="none" result="top" />
				<feImage href={bottom} x={EDGE} y={size.h - EDGE} width={size.w - 2 * EDGE} height={EDGE} preserveAspectRatio="none" result="bottom" />
				<feMerge result="map">
					{["still", "left", "right", "top", "bottom"].map((layer) => (
						<feMergeNode key={layer} in={layer} />
					))}
				</feMerge>
				<feDisplacementMap in="SourceGraphic" in2="map" scale="36" xChannelSelector="R" yChannelSelector="G" />
			</filter>
		</svg>
	);
	return [surface, filter];
}
