// Preferences, sound and brand intro.
const store = { get: k => { try { return localStorage.getItem(k); } catch { return null; } }, set: (k, v) => { try { localStorage.setItem(k, v); } catch {} } };
const reduced = matchMedia('(prefers-reduced-motion:reduce)');
const prefs = {
	// The system setting decides until the person picks something on the site
	motion: store.get('yimall-motion') ? store.get('yimall-motion') === 'on' : !reduced.matches,
	// Sound is opt-in
	sound: store.get('yimall-sound') === 'on'
};

// Short synthesized sounds: nothing to download. Browsers keep them silent until the first interaction.
let audio;
const wake = () => { if (!prefs.sound) return; audio ??= new AudioContext(); if (audio.state === 'suspended') audio.resume(); };
const note = (freq, at = 0, length = .09, level = .05) => {
	if (!prefs.sound || !audio || audio.state !== 'running') return;
	const t = audio.currentTime + at, o = audio.createOscillator(), g = audio.createGain();
	o.type = 'triangle'; o.frequency.value = freq;
	g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(level, t + .006); g.gain.exponentialRampToValueAtTime(.0001, t + length);
	o.connect(g).connect(audio.destination); o.start(t); o.stop(t + length);
};
// One note per piece of the symbol: base, block, arch
const PIECES = [196, 294, 392];
const sound = {
	lock: i => note(PIECES[i], 0, .14, .06),
	next: () => note(392), back: () => note(294), error: () => note(147, 0, .16),
	done: () => PIECES.forEach((f, i) => note(f, i * .09, .22, .06)), toggle: () => note(330)
};
addEventListener('pointerdown', wake, { capture: true });
addEventListener('keydown', wake, { capture: true });

const toggles = labels => ['sound', 'motion'].map(k => `<button type="button" role="switch" class="tog${labels ? ' named' : ''}" data-pref="${k}"><b></b>${labels ? `<span>${k === 'sound' ? 'Sonido' : 'Animaciones'}</span><i class="track-s"></i>` : ''}</button>`).join('');
const paint = () => {
	document.documentElement.classList.toggle('still', !prefs.motion);
	document.querySelectorAll('[data-pref]').forEach(b => {
		const k = b.dataset.pref, on = prefs[k], name = k === 'sound' ? 'Sonido' : 'Animaciones';
		b.setAttribute('aria-checked', on); b.setAttribute('aria-label', name); b.title = `${name}: ${on ? 'sí' : 'no'}`;
		b.querySelector('b').innerHTML = icon(k === 'sound' ? (on ? 'volume-2' : 'volume-x') : (on ? 'sparkles' : 'circle-pause'));
	});
};
document.addEventListener('click', e => {
	const b = e.target.closest('[data-pref]'); if (!b) return;
	const k = b.dataset.pref; prefs[k] = !prefs[k]; store.set('yimall-' + k, prefs[k] ? 'on' : 'off');
	if (k === 'sound' && prefs.sound) { wake(); setTimeout(sound.toggle, 40); }
	if (k === 'motion' && !prefs.motion) endIntro();
	paint();
});

// Intro: the full logo assembles, then its distinctive element travels to the top and stays as the page mark (intro.three.js).
const EASE = 'cubic-bezier(.22,1,.36,1)';
let running = [], introOn = false, stopScene, ending;
const endIntro = () => {
	if (!introOn) return;
	introOn = false; clearTimeout(ending); stopScene?.(); running.forEach(a => a.finish()); running = [];
	document.body.classList.remove('intro'); store.set('yimall-intro', 'seen');
	document.querySelector('.introbar')?.remove();
};
const playIntro = () => {
	const mark = document.querySelector('.mark');
	if (!document.querySelector('.hero') || !prefs.motion || introOn || !window.YimallIntro) return;
	scrollTo({ top: 0, behavior: 'instant' });
	// The real mark takes over in the exact place where the element lands
	stopScene = YimallIntro.start({ target: mark.getBoundingClientRect(), onLand: i => sound.lock(i), onArrive: () => document.body.classList.remove('intro') });
	if (!stopScene) return;
	introOn = true; document.body.classList.add('intro');
	document.body.insertAdjacentHTML('beforeend', `<div class="introbar">${toggles(true).split('</button>')[0]}</button><button type="button" class="btn soft end skip">Saltar intro${leaf('arrow-right')}</button></div>`);
	paint();
	const { hold, total } = YimallIntro.TIMES;
	const go = (el, frames, o) => { const a = el.animate(frames, { easing: EASE, fill: 'both', ...o }); a.finished.then(() => a.cancel()).catch(() => {}); running.push(a); };
	const rise = [{ opacity: 0, transform: 'translateY(16px)' }, { opacity: 1, transform: 'none' }], fade = [{ opacity: 0 }, { opacity: 1 }];
	document.querySelectorAll('.hero .txt>*').forEach((el, i) => go(el, rise, { duration: 400, delay: hold + 120 + i * 50 }));
	go(document.querySelector('.hero .art'), fade, { duration: 500, delay: hold + 200 });
	document.querySelectorAll('.nav,.top').forEach(el => go(el, fade, { duration: 400, delay: hold + 200 }));
	// A timer, not a frame callback: it also ends in a background tab
	ending = setTimeout(endIntro, total);
};
// Any intent to use the page ends the intro. The sound control does not.
['pointerdown', 'keydown', 'wheel', 'touchmove'].forEach(t => addEventListener(t, e => { if (introOn && !e.target.closest?.('.introbar [data-pref]')) endIntro(); }, { passive: true }));
document.addEventListener('click', e => { if (e.target.closest('[data-replay]')) playIntro(); });

// Language switcher: two real links. The active copy sits on top and is revealed with a clip, so color and shape move as one.
const LANGS = [['es', 'ES', 'Español'], ['en', 'EN', 'English']];
let lang = 'es';
const langs = (full = false) => {
	const row = LANGS.map(([c, s, l]) => `<span>${full ? l : s}</span>`).join('');
	return `<div class="langs${full ? ' full' : ''}" role="group" aria-label="Idioma" data-on="${lang}">${LANGS.map(([c, s, l]) => `<a href="#" lang="${c}" hreflang="${c}" data-lang="${c}" aria-label="${l}"${c === lang ? ' aria-current="true"' : ''}>${full ? l : s}</a>`).join('')}<div class="on" aria-hidden="true">${row}</div></div>`;
};
document.addEventListener('click', e => {
	const a = e.target.closest('[data-lang]'); if (!a) return;
	// The portal opens the equivalent page; the mockup only shows the control
	e.preventDefault(); lang = a.dataset.lang;
	document.querySelectorAll('.langs').forEach(g => { g.dataset.on = lang; g.querySelectorAll('a').forEach(x => x.dataset.lang === lang ? x.setAttribute('aria-current', 'true') : x.removeAttribute('aria-current')); });
});
