// Interactive layer: cursor light, one-time entrances, moving mesh, liquid glass and navigation states (WEB-ADR-013).
// Everything here is an enhancement: without it, the page shows its final state.
const seen = (el, fn, o) => new IntersectionObserver(es => es.forEach(e => fn(e.isIntersecting, e.target)), o).observe(el);

// A soft light follows the cursor inside a cell. Touch screens get the pressed state from CSS.
if (matchMedia('(hover:hover) and (pointer:fine)').matches) document.querySelectorAll('.cell').forEach(c => {
	c.insertAdjacentHTML('afterbegin', '<span class="light" aria-hidden="true"></span>');
	c.addEventListener('pointermove', e => {
		if (!prefs.motion) return;
		const r = c.getBoundingClientRect();
		c.style.setProperty('--x', `${e.clientX - r.left}px`); c.style.setProperty('--y', `${e.clientY - r.top}px`);
	});
});

// The pieces of each demonstration arrive once. Text is never part of it.
document.querySelectorAll('.services .cell').forEach(c => {
	if (!prefs.motion) return;
	c.classList.add('wait');
	const io = new IntersectionObserver(([e]) => { if (e.isIntersecting) { c.classList.remove('wait'); io.disconnect(); } }, { threshold: .35 });
	io.observe(c);
});

// The mesh only moves while it is on screen
document.querySelectorAll('.drift').forEach(d => seen(d.parentElement, (on) => d.classList.toggle('run', on)));

// Navigation: opaque over a glass cell, and mango only while no other accent is visible
const chrome_ = [...document.querySelectorAll('.nav,.bar')];
const hits = (a, b) => a.width && b.width && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
const check = () => {
	const view = new DOMRect(0, 0, innerWidth, innerHeight);
	const accent = [...document.querySelectorAll('main .btn.accent,main .build.lit')].some(x => hits(x.getBoundingClientRect(), view));
	const panes = [...document.querySelectorAll('.pane')].map(p => p.getBoundingClientRect());
	chrome_.forEach(n => {
		const r = n.getBoundingClientRect();
		n.classList.toggle('solid', panes.some(p => hits(p, r)));
		n.querySelector('a.btn').classList.toggle('accent', !accent);
	});
};
let queued;
const queue = () => { queued ??= requestAnimationFrame(() => { queued = null; check(); }); };
addEventListener('scroll', queue, { passive: true }); addEventListener('resize', queue);
document.querySelectorAll('.stepper,.aside').forEach(x => new MutationObserver(queue).observe(x, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] }));
check();

// Liquid glass: refraction at the edge. Only Chromium renders SVG filters in backdrop-filter; the rest keep plain glass.
if (navigator.userAgentData?.brands.some(b => b.brand === 'Chromium')) {
	const NS = 'http://www.w3.org/2000/svg';
	const defs = document.body.appendChild(document.createElementNS(NS, 'svg'));
	defs.setAttribute('width', 0); defs.setAttribute('height', 0); defs.setAttribute('aria-hidden', 'true'); defs.style.position = 'absolute';
	const EDGE = 18;
	const map = (w, h, radius) => {
		const c = Object.assign(document.createElement('canvas'), { width: w, height: h }), g = c.getContext('2d'), img = g.createImageData(w, h);
		const r = Math.min(radius, w / 2, h / 2);
		for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
			// Distance to the rounded edge and direction towards it
			const qx = Math.max(r - x, x - (w - 1 - r), 0) * (x < w / 2 ? -1 : 1), qy = Math.max(r - y, y - (h - 1 - r), 0) * (y < h / 2 ? -1 : 1);
			const l = Math.hypot(qx, qy) || 1, d = r - l, k = d < EDGE ? (1 - Math.max(d, 0) / EDGE) ** 2 : 0, i = (y * w + x) * 4;
			img.data[i] = 128 - 127 * k * qx / l; img.data[i + 1] = 128 - 127 * k * qy / l; img.data[i + 2] = 128; img.data[i + 3] = 255;
		}
		g.putImageData(img, 0, 0); return c.toDataURL();
	};
	document.querySelectorAll('.nav,.bar,.pane').forEach((el, i) => {
		const id = `liquid-${i}`; let last = '';
		new ResizeObserver(() => {
			const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
			if (!w || !h || last === `${w}x${h}`) return;
			last = `${w}x${h}`; document.getElementById(id)?.remove();
			defs.insertAdjacentHTML('beforeend', `<filter id="${id}" x="0" y="0" width="${w}" height="${h}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feImage href="${map(w, h, parseFloat(getComputedStyle(el).borderTopLeftRadius))}" x="0" y="0" width="${w}" height="${h}" result="m"/><feDisplacementMap in="SourceGraphic" in2="m" scale="36" xChannelSelector="R" yChannelSelector="G"/></filter>`);
			el.style.setProperty('--liquid', `url(#${id})`); el.classList.add('liquid');
		}).observe(el);
	});
}
