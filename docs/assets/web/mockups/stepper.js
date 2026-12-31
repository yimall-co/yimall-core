// Contact stepper: one question per step. Answers live only in memory.
const D = { service: '', name: '', idea: '', mail: '', company: '', phone: '', ok: false };
const total = 5;
let step = 1, status = '', problem = '', opened = false;
const esc = s => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const first = () => esc(D.name.trim().split(/\s+/)[0] || '');
const serviceName = () => (D.service === 'launch' ? 'Lanzar un producto digital' : T.services.find(s => s.id === D.service)?.name || '');
const over = (v, max) => v.length > max ? `Te sobran ${v.length - max} caracteres. El máximo es ${max.toLocaleString('es-CO', { useGrouping: 'always' })}.` : '';
const phoneOk = v => !v.trim() || (/^\+?[\d\s]+$/.test(v.trim()) && /^\d{7,15}$/.test(v.replace(/\D/g, '')));
const STEPS = {
	1: { q: () => '¿Qué quieres hacer?', help: 'Elige lo más cercano. Lo afinamos juntos.', check: () => D.service ? '' : 'Elige una opción para seguir.' },
	2: { q: () => '¿Cómo te llamas?', help: 'Primera pieza en su lugar.', check: () => D.name.trim() ? over(D.name.trim(), 100) : 'Escribe tu nombre para seguir.' },
	3: { q: () => `${first()}, ¿qué tienes en mente?`, help: 'Con dos o tres frases es suficiente.', check: () => D.idea.trim() ? over(D.idea.trim(), 2000) : 'Cuéntanos algo de tu idea para seguir.' },
	4: { q: () => '¿A qué correo te respondemos?', help: 'Ya tenemos la idea. Falta poco.', check: () => /^\S+@\S+\.\S+$/.test(D.mail) ? over(D.mail, 254) : 'Escribe el correo completo, por ejemplo ana@ejemplo.com.' },
	5: { q: () => `Todo encaja, ${first()}`, help: 'Revisa y envía.', check: () => over(D.company.trim(), 100) || (phoneOk(D.phone) ? '' : 'Revisa el teléfono: usa de 7 a 15 dígitos, por ejemplo +57 300 123 4567.') || (D.ok ? '' : 'Marca la autorización para poder enviar.') }
};
const input = (id, type, auto) => `<input id="q" data-f="${id}" type="${type}" autocomplete="${auto}" value="${esc(D[id])}" aria-describedby="q-help q-err" ${problem ? 'aria-invalid="true" class="bad"' : ''}>`;
const body = () => ({
	1: () => `<div class="picks" role="radiogroup" aria-labelledby="q-title" aria-describedby="q-help q-err">${[T.launch, ...T.services].map(s => `<label><input type="radio" name="s" value="${s.id}" ${s.id === D.service ? 'checked' : ''}><span><svg viewBox="${s.box}" aria-hidden="true"><path d="${s.d}"/></svg><strong>${s.verb}</strong><small>${s.name}</small></span></label>`).join('')}</div>`,
	2: () => input('name', 'text', 'given-name'),
	3: () => `<textarea id="q" data-f="idea" aria-describedby="q-help q-err" class="${problem ? 'bad' : ''}">${esc(D.idea)}</textarea>`,
	4: () => input('mail', 'email', 'email'),
	5: () => `<dl>${[['Quieres', serviceName(), 1], ['Tu idea', esc(D.idea), 3], ['Te respondemos a', esc(D.mail), 4]].map(([k, v, n]) => `<div><dt>${k}</dt><dd>${v}</dd><button type="button" class="tog" data-go="${n}" aria-label="Editar: ${k}">${icon('pencil', 18)}</button></div>`).join('')}</dl>
${opened ? `<div class="extra"><label>Empresa <small>(opcional)</small><input data-f="company" autocomplete="organization" value="${esc(D.company)}"></label><label>Teléfono <small>(opcional)</small><input data-f="phone" type="tel" autocomplete="tel" value="${esc(D.phone)}"></label></div>` : `<button type="button" class="btn soft" data-more>${leaf('plus')}Agregar empresa o teléfono</button>`}
<label class="check"><input type="checkbox" data-f="ok" ${D.ok ? 'checked' : ''}><span>Autorizo el tratamiento de mis datos según la <a href="#">política de datos</a>.</span></label>`
})[step]();
const view = () => status === 'sent'
	? `<div class="step"><p class="count">Enviado</p><h3 class="q" id="q-title" tabindex="-1">Recibimos tu proyecto, ${first()}</h3><p class="help">Llegó a hola@yimall.co. Si quieres sumar algo, escríbenos por WhatsApp.</p></div><div class="go-row"><a class="btn" href="#">${icon('message-circle')}Abrir WhatsApp</a></div>`
	: `<div class="track"><p class="count" id="q-count">Paso ${step} de ${total}</p><i aria-hidden="true">${Array.from({ length: total }, (_, i) => `<u class="${i < step ? 'on' : ''}"></u>`).join('')}</i></div>
<div class="step">${status === 'failed' ? '<p class="err" role="alert">Tu mensaje no se envió. Conservamos lo que escribiste: inténtalo de nuevo, abre WhatsApp o escribe a hola@yimall.co.</p>' : ''}
${step > 1 && step < 5 ? `<label class="q" id="q-title" for="q">${STEPS[step].q()}</label>` : `<h3 class="q" id="q-title" tabindex="-1">${STEPS[step].q()}</h3>`}<p class="help" id="q-help">${STEPS[step].help}</p>${body()}<p class="err" id="q-err" role="alert">${problem}</p></div>
<div class="go-row">${step > 1 ? `<button type="button" class="btn ghost" data-go="${step - 1}">${icon('arrow-left')}Atrás</button>` : ''}<button class="btn ${step === total ? 'accent' : ''}">${step === total ? T.cta : `Siguiente${icon('arrow-right')}`}</button></div>`;

// The symbol comes together as the person moves forward
const assemble = () => {
	const left = status === 'sent' ? 0 : (total + 1 - step) / total;
	document.querySelectorAll('.build').forEach(s => { s.style.setProperty('--gap', left); s.classList.toggle('lit', status === 'sent'); });
};
const buildSymbol = cls => `<svg class="build ${cls}" viewBox="-420 -420 2270 2900" aria-hidden="true"><path class="pb" d="${BASE}"/><path class="pc" d="${BLOCK}"/><path class="pa" d="${ARCH}"/></svg>`;
const renderStep = (dir = 0, focus = true) => {
	const f = document.querySelector('.stepper'); if (!f) return;
	f.querySelector('.panel').innerHTML = view(); assemble();
	if (dir && prefs.motion) f.querySelector('.step').animate([{ opacity: 0, transform: `translateX(${dir * 24}px)` }, { opacity: 1, transform: 'none' }], { duration: 240, easing: EASE });
	if (focus) (f.querySelector('#q') || f.querySelector('#q-title')).focus({ preventScroll: true });
};
const setupStepper = selected => {
	if (selected) D.service = selected;
	const f = document.querySelector('.stepper'); if (!f) return;
	const ask = Number(Q.get('step')) || 0;
	if (form || ask > 1) Object.assign(D, { service: D.service || 'software', name: 'Ana', idea: 'Queremos lanzar una aplicación para agendar citas.', mail: 'ana@ejemplo.com' });
	if (ask) step = Math.min(ask, total);
	if (form === 'error') { step = 4; D.mail = 'ana@'; problem = STEPS[4].check(); }
	if (form === 'failed') { step = 5; D.ok = true; status = 'failed'; }
	if (form === 'sent') status = 'sent';
	renderStep(0, false);
	f.addEventListener('input', e => { const k = e.target.dataset.f; if (k) D[k] = e.target.type === 'checkbox' ? e.target.checked : e.target.value; else if (e.target.name === 's') D.service = e.target.value; });
	f.addEventListener('click', e => {
		const go = e.target.closest('[data-go]');
		if (go) { const n = Number(go.dataset.go); problem = status = ''; step = n; sound.back(); renderStep(-1); }
		if (e.target.closest('[data-more]')) { opened = true; renderStep(0, false); f.querySelector('.extra input').focus({ preventScroll: true }); }
	});
	f.addEventListener('submit', e => {
		e.preventDefault(); status = '';
		problem = STEPS[step].check();
		if (problem) { sound.error(); return renderStep(); }
		if (step < total) { step++; sound.next(); return renderStep(1); }
		status = 'sent'; sound.done(); renderStep(1);
	});
};
