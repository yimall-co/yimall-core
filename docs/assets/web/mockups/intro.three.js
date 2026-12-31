// Brand intro in Three.js. The full logo assembles in depth, then its distinctive element leaves and becomes the page mark.
// Source of intro.bundle.js; see README.md to rebuild.
import { PerspectiveCamera, Scene, WebGLRenderer, Group, Mesh, MeshBasicMaterial, ShapeGeometry } from 'three';
import { SVGLoader } from 'three/examples/jsm/loaders/SVGLoader.js';
import LOGO from '../../../brand/logo-versions/svg/logo-horizontal-warm-white.svg';

const COLOR = '#F5F1EB';
// Same curve as the brand token cubic-bezier(.22,1,.36,1)
const ease = t => 1 - (1 - Math.min(Math.max(t, 0), 1)) ** 5;
export const TIMES = { land: 700, hold: 1250, leave: 600, total: 1950 };

// Returns stop(), or null when WebGL is not available. `target` is the box of the mark in the page.
export function start({ target, onLand, onArrive }) {
	const W = innerWidth, H = innerHeight;
	let renderer;
	try { renderer = new WebGLRenderer({ antialias: true, alpha: true }); } catch { return null; }
	const canvas = renderer.domElement;
	canvas.className = 'intro-canvas'; canvas.setAttribute('aria-hidden', 'true');
	renderer.setPixelRatio(Math.min(devicePixelRatio, 2)); renderer.setSize(W, H);
	document.body.append(canvas);

	// At z = 0 one unit is one CSS pixel
	const fov = 35, D = H / 2 / Math.tan(fov * Math.PI / 360);
	const camera = new PerspectiveCamera(fov, W / H, 1, D * 6);
	camera.position.z = D;
	const scene = new Scene(), logo = new Group();
	scene.add(logo);

	const { paths } = new SVGLoader().parse(LOGO);
	const box = LOGO.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/).slice(1).map(Number);
	const width = Math.min(W * .74, 600), k = width / box[0];
	const parts = paths.map(p => {
		const geometry = new ShapeGeometry(SVGLoader.createShapes(p), 24);
		geometry.computeBoundingBox();
		const b = geometry.boundingBox, cx = (b.min.x + b.max.x) / 2, cy = (b.min.y + b.max.y) / 2;
		geometry.translate(-cx, -cy, 0); geometry.scale(k, -k, 1);
		// Flipping y reverses the winding, so both sides are drawn
		const mesh = new Mesh(geometry, new MeshBasicMaterial({ color: COLOR, transparent: true, side: 2 }));
		mesh.userData = { x: (cx - box[0] / 2) * k, y: (box[1] / 2 - cy) * k, w: (b.max.x - b.min.x) * k };
		logo.add(mesh);
		return mesh;
	});
	// Order in the official file: arch, base, distinctive element, then the letters
	const [arch, base, element, ...letters] = parts;
	letters.sort((a, b) => a.userData.x - b.userData.x);
	// Straight paths in depth: no turns, no bounce, no blur
	const moves = [
		[base, 0, [-W * .7, 0, 200]], [arch, 90, [0, H * .9, 200]], [element, 180, [0, 0, D * .92]],
		...letters.map((m, i) => [m, 380 + i * 45, [60, 0, -160]])
	];

	// The mark is smaller than the element in the logo: it gets there by moving away, not by scaling
	const e = element.userData, far = e.w / target.width, end = [
		(target.x + target.width / 2 - W / 2) * far, (H / 2 - target.y - target.height / 2) * far, D - D * far
	];
	let frame, t0, landed = 0, arrived = false;
	const tick = now => {
		t0 ??= now;
		const t = now - t0;
		for (const [m, delay, from] of moves) {
			const p = ease((t - delay) / TIMES.land), { x, y } = m.userData;
			m.position.set(x + from[0] * (1 - p), y + from[1] * (1 - p), from[2] * (1 - p));
			m.material.opacity = Math.min(1, Math.max(0, (t - delay) / 160));
		}
		while (landed < 3 && t > moves[landed][1] + 330) onLand?.(landed++);
		if (t > TIMES.hold) {
			const p = ease((t - TIMES.hold) / TIMES.leave), out = Math.max(0, 1 - (t - TIMES.hold) / 220);
			for (const m of parts) if (m !== element) m.material.opacity = out;
			element.position.set(e.x + (end[0] - e.x) * p, e.y + (end[1] - e.y) * p, end[2] * p);
		}
		renderer.render(scene, camera);
		if (t < TIMES.hold + TIMES.leave) frame = requestAnimationFrame(tick);
		else if (!arrived) { arrived = true; onArrive?.(); }
	};
	// Upload shapes and compile the shader before the clock starts, so the first frames are not dropped
	parts.forEach(m => { m.material.opacity = 0; });
	renderer.render(scene, camera);
	frame = requestAnimationFrame(tick);
	return () => {
		cancelAnimationFrame(frame);
		parts.forEach(m => { m.geometry.dispose(); m.material.dispose(); });
		renderer.dispose(); renderer.forceContextLoss(); canvas.remove();
	};
}
