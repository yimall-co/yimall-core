import { Mesh, MeshBasicMaterial, PerspectiveCamera, Scene, ShapeGeometry, WebGLRenderer } from "three";
import { SVGLoader } from "three/addons/loaders/SVGLoader.js";

/**
 * The full logo assembles in depth, then its distinctive element travels to the
 * top and becomes the page mark. Straight paths only: no turns, bounce or blur
 * (WEB-ADR-017). Flat color, no lights: the logo takes no effects.
 */
export const TIMES = { land: 700, hold: 1250, leave: 600, total: 1950 } as const;

// Same curve as the brand token cubic-bezier(.22,1,.36,1)
const ease = (t: number) => 1 - (1 - Math.min(Math.max(t, 0), 1)) ** 5;

type Options = {
	/** Official horizontal logo file. */
	logo: string;
	color: string;
	/** Box of the mark in the page: where the element must land. */
	target: DOMRect;
	onLand?: (piece: number) => void;
};

/** Returns `stop()`, or `null` when WebGL is not available. */
export function startIntro({ logo, color, target, onLand }: Options): (() => void) | null {
	const width = innerWidth;
	const height = innerHeight;
	let renderer: WebGLRenderer;
	try {
		renderer = new WebGLRenderer({ antialias: true, alpha: true });
	} catch {
		return null;
	}
	const canvas = renderer.domElement;
	canvas.className = "pointer-events-none fixed inset-0 z-25";
	canvas.dataset.introCanvas = "";
	canvas.setAttribute("aria-hidden", "true");
	renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
	renderer.setSize(width, height);
	document.body.append(canvas);

	// At z = 0 one unit is one CSS pixel.
	const fov = 35;
	const distance = height / 2 / Math.tan((fov * Math.PI) / 360);
	const camera = new PerspectiveCamera(fov, width / height, 1, distance * 6);
	camera.position.z = distance;
	const scene = new Scene();

	const [boxWidth = 1, boxHeight = 1] = logo.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/)?.slice(1).map(Number) ?? [];
	const scale = Math.min(width * 0.74, 600) / boxWidth;
	const parts = new SVGLoader().parse(logo).paths.map((path) => {
		const geometry = new ShapeGeometry(SVGLoader.createShapes(path), 24);
		geometry.computeBoundingBox();
		const box = geometry.boundingBox!;
		const cx = (box.min.x + box.max.x) / 2;
		const cy = (box.min.y + box.max.y) / 2;
		geometry.translate(-cx, -cy, 0);
		geometry.scale(scale, -scale, 1);
		// Flipping y reverses the winding, so both sides are drawn.
		const material = new MeshBasicMaterial({ color, transparent: true, side: 2, opacity: 0 });
		const mesh = new Mesh(geometry, material);
		const home = { x: (cx - boxWidth / 2) * scale, y: (boxHeight / 2 - cy) * scale, w: (box.max.x - box.min.x) * scale };
		scene.add(mesh);
		return { mesh, material, home };
	});

	// Order in the official file: arch, base, distinctive element, then the letters.
	const [arch, base, element, ...letters] = parts;
	if (!arch || !base || !element) {
		renderer.dispose();
		canvas.remove();
		return null;
	}
	letters.sort((a, b) => a.home.x - b.home.x);
	type Move = [(typeof parts)[number], number, [number, number, number]];
	const moves: Move[] = [
		[base, 0, [-width * 0.7, 0, 200]],
		[arch, 90, [0, height * 0.9, 200]],
		[element, 180, [0, 0, distance * 0.92]],
		...letters.map((letter, i): Move => [letter, 380 + i * 45, [60, 0, -160]]),
	];

	// The mark is smaller than the element in the logo: it gets there by moving away, not by scaling.
	const far = element.home.w / target.width;
	const end = {
		x: (target.x + target.width / 2 - width / 2) * far,
		y: (height / 2 - target.y - target.height / 2) * far,
		z: distance - distance * far,
	};

	let frame = 0;
	let started: number | undefined;
	let landed = 0;
	const tick = (now: number) => {
		started ??= now;
		const t = now - started;
		for (const [{ mesh, material, home }, delay, from] of moves) {
			const p = ease((t - delay) / TIMES.land);
			mesh.position.set(home.x + from[0] * (1 - p), home.y + from[1] * (1 - p), from[2] * (1 - p));
			material.opacity = Math.min(1, Math.max(0, (t - delay) / 160));
		}
		while (landed < 3 && t > moves[landed]![1] + 330) onLand?.(landed++);
		if (t > TIMES.hold) {
			const p = ease((t - TIMES.hold) / TIMES.leave);
			const out = Math.max(0, 1 - (t - TIMES.hold) / 220);
			for (const part of parts) if (part !== element) part.material.opacity = out;
			element.mesh.position.set(element.home.x + (end.x - element.home.x) * p, element.home.y + (end.y - element.home.y) * p, end.z * p);
		}
		renderer.render(scene, camera);
		if (t < TIMES.total) frame = requestAnimationFrame(tick);
	};
	// Upload shapes and compile the shader before the clock starts, so no first frame drops.
	renderer.render(scene, camera);
	frame = requestAnimationFrame(tick);

	return () => {
		cancelAnimationFrame(frame);
		for (const { mesh, material } of parts) {
			mesh.geometry.dispose();
			material.dispose();
		}
		renderer.dispose();
		renderer.forceContextLoss();
		canvas.remove();
	};
}
