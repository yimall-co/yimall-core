"use client";

import { Canvas, useFrame, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import { CanvasTexture, ExtrudeGeometry, type PerspectiveCamera, SRGBColorSpace } from "three";
import { SVGLoader } from "three/addons/loaders/SVGLoader.js";
import { ARCH, BASE, BLOCK } from "@/components/brand/shapes";

/** Units are those of the isotype file, so the scene lines up with the static SVG. */
const W = 1430;
const H = 2053;
/** The canvas is 8% larger on each side than the drawing (`.hero-scene`). */
const BLEED = 1.16;
const FOV = 24;
const DISTANCE = (H * BLEED) / 2 / Math.tan((FOV * Math.PI) / 360);
const CODE = ["pub struct Product {", "  name: Name,", "  owner: Client,", "}", "", "impl Product {", "  pub fn build() {", "    let idea =", "      listen();", "    let plan =", "      design(idea);", "", "    test(&plan);", "    ship(plan)", "  }", "}"];

const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(`--color-${name}`).trim();

/** Same samples the SVG shows, painted on a texture: nothing to download. */
function paint(draw: (ctx: CanvasRenderingContext2D) => void) {
	const canvas = document.createElement("canvas");
	canvas.width = W / 2;
	canvas.height = Math.ceil(H / 2);
	const ctx = canvas.getContext("2d")!;
	ctx.scale(0.5, 0.5);
	draw(ctx);
	const texture = new CanvasTexture(canvas);
	texture.colorSpace = SRGBColorSpace;
	texture.flipY = false;
	texture.repeat.set(1 / W, 1 / H);
	return texture;
}

const fill = (ctx: CanvasRenderingContext2D, color: string, x: number, y: number, w: number, h: number) => {
	ctx.fillStyle = token(color);
	ctx.fillRect(x, y, w, h);
};

const PIECES = [
	{
		d: BASE,
		z: 0,
		side: "outline",
		draw: (ctx: CanvasRenderingContext2D) => {
			fill(ctx, "secondary", 0, 0, W, H);
			ctx.fillStyle = token("on-primary-muted");
			ctx.font = "32px ui-monospace, Consolas, monospace";
			CODE.forEach((line, i) => ctx.fillText(line, 60, 860 + i * 58));
		},
	},
	{
		d: ARCH,
		z: 70,
		side: "outline-subtle",
		draw: (ctx: CanvasRenderingContext2D) => {
			fill(ctx, "neutral", 0, 0, W, H);
			ctx.fillStyle = token("primary");
			ctx.font = `800 236px ${getComputedStyle(document.body).fontFamily}`;
			ctx.translate(1335, 1440);
			ctx.rotate(-Math.PI / 2);
			ctx.fillText("yimall.co", 0, 0);
		},
	},
	{
		d: BLOCK,
		z: 150,
		side: "secondary",
		draw: (ctx: CanvasRenderingContext2D) => {
			fill(ctx, "outline", 0, 0, W, H);
			ctx.fillStyle = token("neutral");
			ctx.fill(new Path2D("M673 837V977L793 907Z"));
			fill(ctx, "secondary", 568, 1045, 294, 14);
			fill(ctx, "neutral", 568, 1045, 120, 14);
		},
	},
] as const;

const DEPTH = 70;

function Piece({ d, z, side, draw }: (typeof PIECES)[number]) {
	const geometry = useMemo(() => {
		const [path] = new SVGLoader().parse(`<svg xmlns="http://www.w3.org/2000/svg"><path d="${d}"/></svg>`).paths;
		return new ExtrudeGeometry(SVGLoader.createShapes(path!), { depth: DEPTH, bevelEnabled: false, curveSegments: 24 });
	}, [d]);
	const texture = useMemo(() => paint(draw), [draw]);
	const color = useMemo(() => token(side), [side]);
	useEffect(
		() => () => {
			geometry.dispose();
			texture.dispose();
		},
		[geometry, texture],
	);
	// SVG has y down: flip it, and keep the painted face at depth z.
	return (
		<mesh geometry={geometry} position={[-W / 2, H / 2, z - DEPTH]} scale={[1, -1, 1]}>
			<meshBasicMaterial attach="material-0" map={texture} side={2} />
			<meshBasicMaterial attach="material-1" color={color} side={2} />
		</mesh>
	);
}

/**
 * The pointer moves the camera sideways while the plane of the base stays put:
 * real parallax without ever turning the symbol.
 */
function Depth() {
	const invalidate = useThree((state) => state.invalidate);
	const gl = useThree((state) => state.gl);
	const target = useRef({ x: 0, y: 0 });
	const current = useRef({ x: 0, y: 0 });

	useEffect(() => {
		const hero = gl.domElement.closest(".hero") as HTMLElement | null;
		const move = (event: PointerEvent) => {
			target.current = { x: (event.clientX / innerWidth - 0.5) * 2, y: (event.clientY / innerHeight - 0.5) * 2 };
			invalidate();
		};
		hero?.addEventListener("pointermove", move);
		return () => hero?.removeEventListener("pointermove", move);
	}, [gl, invalidate]);

	useFrame(({ camera, size }) => {
		const c = current.current;
		c.x += (target.current.x - c.x) * 0.08;
		c.y += (target.current.y - c.y) * 0.08;
		const cam = camera as PerspectiveCamera;
		const perUnit = size.height / (H * BLEED);
		cam.position.set(c.x * 260, -c.y * 180, DISTANCE);
		cam.setViewOffset(size.width, size.height, -c.x * 260 * perUnit, -c.y * 180 * perUnit, size.width, size.height);
		if (Math.abs(target.current.x - c.x) + Math.abs(target.current.y - c.y) > 0.002) invalidate();
	});
	return null;
}

export default function HeroScene({ onReady }: { onReady: () => void }) {
	return (
		<Canvas
			flat
			frameloop="demand"
			dpr={[1, 2]}
			gl={{ antialias: true, alpha: true }}
			camera={{ fov: FOV, position: [0, 0, DISTANCE], near: 100, far: DISTANCE * 2 }}
			onCreated={({ invalidate }) => {
				invalidate();
				requestAnimationFrame(onReady);
			}}
		>
			{PIECES.map((piece) => (
				<Piece key={piece.d.slice(0, 12)} {...piece} />
			))}
			<Depth />
		</Canvas>
	);
}
