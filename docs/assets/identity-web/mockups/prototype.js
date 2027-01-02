// Interactive prototype: nothing is sent or saved. In sign-in, the password
// «mal» and the code 000000 show the errors.
const $ = (selector, root = document) => root.querySelector(selector);
const app = $("#app");
const escape = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
const logo = ["purple p", "warm-white w"].map((v) => `<img class="logo ${v.split(" ")[1]}" src="../../../brand/logo-versions/svg/logo-horizontal-${v.split(" ")[0]}.svg" alt="Yimall">`).join("");
const symbol = () => `<svg class="symbol" viewBox="-420 -420 2270 2900" aria-hidden="true"><path class="base" d="${PIECES.base}"/><path class="block" d="${PIECES.block}"/><path class="arch" d="${PIECES.arch}"/></svg>`;
const field = ({ name, label, type = "text", value = "", auto = "off", mode = "", extra = "", cls = "" }) =>
	`<div class="field"><label for="${name}">${label}</label><div class="box ${cls}"><input id="${name}" name="${name}" type="${type}" value="${escape(value)}" autocomplete="${auto}" inputmode="${mode}" aria-describedby="${name}-error">${extra}</div><p class="error" id="${name}-error" role="alert"></p></div>`;
const MONTHS = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const range = (from, to) => Array.from({ length: Math.abs(to - from) + 1 }, (_, i) => from + Math.sign(to - from) * i);
const choice = ({ name, label, options, value = "", auto }) =>
	`<div class="field"><label for="${name}">${label}</label><div class="box pick"><select id="${name}" name="${name}" autocomplete="${auto}" aria-describedby="birth-error" required><option value="" hidden></option>${options.map(([v, t]) => `<option value="${v}"${String(v) === value ? " selected" : ""}>${t}</option>`).join("")}</select></div></div>`;
const numbers = (from, to) => range(from, to).map((n) => [n, n]);
/** Days of the chosen month; 31 until there is one, and a leap year until the year is known. */
const daysIn = ({ month, year }) => (month ? new Date(+year || 2024, +month, 0).getDate() : 31);
const show = '<button type="button" class="quiet" data-show aria-label="Mostrar la contraseña">Mostrar</button>';
const isEmail = (v) => /^\S+@\S+\.\S+$/.test(v);
const RULES = [["De 8 a 64 caracteres", (v) => v.length >= 8 && v.length <= 64], ["Una mayúscula", (v) => /\p{Lu}/u.test(v)], ["Una minúscula", (v) => /\p{Ll}/u.test(v)], ["Un número", (v) => /\d/.test(v)], ["Un símbolo", (v) => /[^\p{L}\d\s]/u.test(v)]];
const first = () => (data.given || "Ana").trim().split(/\s+/)[0];
let data = {};
let step = 0;
let flow;

const codeStep = (title, help, done) => ({
	title, help, body: () => field({ name: "code", label: "Código de 6 dígitos", auto: "one-time-code", mode: "numeric", cls: "code" }), next: "Confirmar",
	check: (v) => (!/^\d{6}$/.test(v.code) ? { code: "Escribe los 6 dígitos." } : v.code === "000000" ? { code: "El código no es válido o caducó. Revísalo o pide otro." } : null), links: done,
});

const FLOWS = {
	signin: {
		side: "Una sola cuenta para todos los productos de Yimall.", total: 3, counted: false, exit: ["Crear cuenta", "signup"],
		steps: [
			{ title: "Inicia sesión", help: "Escribe el correo de tu cuenta Yimall.", next: "Continuar",
				body: () => field({ name: "email", label: "Correo", type: "email", value: data.email, auto: "username", mode: "email" }) + '<div class="waiting" aria-hidden="true"><input type="password" name="password" autocomplete="current-password" tabindex="-1"></div>',
				check: (v) => (isEmail(v.email) ? null : { email: "Escribe un correo como nombre@ejemplo.com." }) },
			{ title: "Escribe tu contraseña", next: "Entrar", chip: () => data.email,
				body: () => `<input class="waiting" name="email" autocomplete="username" value="${escape(data.email)}" tabindex="-1" aria-hidden="true">` + field({ name: "password", label: "Contraseña", type: "password", value: data.password, auto: "current-password", extra: show }) + '<div class="links" style="margin:-8px 0 0"><label class="check"><input type="checkbox">Recordarme</label><button type="button" class="quiet">¿La olvidaste?</button></div>',
				check: (v) => (!v.password ? { password: "Escribe tu contraseña." } : v.password === "mal" ? { password: "Credenciales incorrectas. Revisa el correo y la contraseña.", clear: "password" } : null) },
			codeStep("Confirma que eres tú", "Abre tu app de códigos y escribe el que aparece.", ["Recibir un código por correo", "Usar un código de respaldo"]),
		],
		done: () => ["Listo", "Te llevamos de vuelta a la aplicación."],
	},
	signup: {
		side: "Cinco pasos cortos. Nada se guarda hasta el final.", total: 5, counted: true, exit: ["Ya tengo cuenta", "signin"],
		steps: [
			{ title: "¿Cuál es tu correo?", help: "Con él entrarás a tu cuenta.", next: "Siguiente", body: () => field({ name: "email", label: "Correo", type: "email", value: data.email, auto: "username", mode: "email" }), check: (v) => (isEmail(v.email) ? null : { email: "Escribe un correo como nombre@ejemplo.com." }) },
			{ title: "¿Cómo te llamas?", next: "Siguiente", body: () => field({ name: "given", label: "Nombre", value: data.given, auto: "given-name" }) + field({ name: "family", label: "Apellidos", value: data.family, auto: "family-name" }), check: (v) => (!v.given.trim() ? { given: "Escribe tu nombre." } : !v.family.trim() ? { family: "Escribe tus apellidos." } : null) },
			{ title: () => `${first()}, ¿cuándo naciste?`, help: "Debes tener 18 años cumplidos.", next: "Siguiente", body: () => `<fieldset class="birth"><legend class="sr">Fecha de nacimiento</legend><div class="date">${choice({ name: "day", label: "Día", value: data.day, auto: "bday-day", options: numbers(1, daysIn(data)) })}${choice({ name: "month", label: "Mes", value: data.month, auto: "bday-month", options: MONTHS.map((m, n) => [n + 1, m]) })}${choice({ name: "year", label: "Año", value: data.year, auto: "bday-year", options: numbers(new Date().getFullYear() - 18, 1900) })}</div><p class="error" id="birth-error" role="alert"></p></fieldset>`,
				check: (v) => { const missing = ["day", "month", "year"].find((n) => !v[n]); if (missing) return { birth: "Elige el día, el mes y el año.", focus: missing }; const limit = new Date(); limit.setFullYear(limit.getFullYear() - 18); return new Date(+v.year, v.month - 1, +v.day) <= limit ? null : { birth: "Debes tener 18 años cumplidos.", focus: "year" }; } },
			{ title: "Crea tu contraseña", next: "Siguiente", body: () => `<input class="waiting" name="email" autocomplete="username" value="${escape(data.email)}" tabindex="-1" aria-hidden="true">` + field({ name: "password", label: "Contraseña", type: "password", value: data.password, auto: "new-password", extra: show }) + `<ul class="rules">${RULES.map(([t]) => `<li>${t}</li>`).join("")}</ul>`, check: (v) => (RULES.every(([, ok]) => ok(v.password)) ? null : { password: "Todavía no cumple todas las reglas." }) },
			{ title: () => `Revisa y termina, ${first()}`, next: "Crear cuenta", accent: true, body: () => `<dl class="review">${[["Correo", data.email, 0], ["Nombre", `${data.given} ${data.family}`, 1], ["Fecha de nacimiento", `${data.day} de ${MONTHS[data.month - 1]} de ${data.year}`, 2]].map(([k, v, n]) => `<div><dt>${k}</dt><dd>${escape(v)}</dd><button type="button" class="quiet" data-go="${n}" aria-label="Editar: ${k}">Editar</button></div>`).join("")}</dl><button type="button" class="quiet" data-extra style="justify-self:start">Agregar alias o teléfono (opcional)</button><div class="fields" style="margin:0" hidden>${field({ name: "alias", label: "Alias (opcional)", auto: "nickname" })}${field({ name: "phone", label: "Teléfono (opcional)", type: "tel", auto: "tel", mode: "tel" })}</div><div><label class="check"><input type="checkbox" name="terms">Acepto los términos y la política de datos</label><p class="error" id="terms-error" role="alert"></p></div>`, check: (v) => (v.terms ? null : { terms: "Acéptalos para crear la cuenta." }) },
			{ ...codeStep("Verifica tu correo", () => `Enviamos un código a ${data.email}. Vale 10 minutos.`, ["Enviar otro código"]), after: true },
		],
		done: () => [`Tu cuenta está lista, ${first()}`, "Ahora inicia sesión con tu correo y tu contraseña."],
	},
};

function converge(progress, done) {
	const gap = done ? 0 : 1 - progress;
	$(".symbol .base").style.transform = `translate(${-400 * gap}px, ${200 * gap}px)`;
	$(".symbol .arch").style.transform = `translate(${400 * gap}px, ${-200 * gap}px)`;
	$(".symbol .block").classList.toggle("done", done);
}

function stage(side, label) {
	app.innerHTML = `<main class="stage mesh"><svg class="glow-shape" viewBox="518 727 395 395" aria-hidden="true"><path d="${PIECES.block}"/></svg><div class="frame glass"><section class="side" aria-label="${label}"><div>${logo}</div>${side}</section><section class="card"></section></div></main>`;
	liquid($(".frame"));
}

const text = (value) => (typeof value === "function" ? value() : value);

function draw(direction = 0) {
	const s = flow.steps[step];
	const progress = flow.counted && !s.after ? `<p class="progress" aria-live="polite">Paso ${step + 1} de ${flow.total}</p><div class="bars" aria-hidden="true">${Array.from({ length: flow.total }, (_, i) => `<i class="${i <= step ? "on" : ""}"></i>`).join("")}</div>` : "";
	const chip = s.chip ? `<div class="chip"><span>${escape(s.chip())}</span><button type="button" class="quiet" data-go="0">Cambiar</button></div>` : "";
	$(".card").innerHTML = `<form class="view" novalidate data-dir="${direction}">${progress}${chip}<h1 tabindex="-1">${escape(text(s.title))}</h1>${s.help ? `<p class="help">${escape(text(s.help))}</p>` : ""}<div class="fields">${s.body()}</div>${Array.isArray(s.links) ? `<div class="links">${s.links.map((l) => `<button type="button" class="quiet">${l}</button>`).join("")}</div>` : ""}<div class="actions">${step && !s.after ? '<button type="button" class="btn soft" data-go="back" style="flex:none">Atrás</button>' : ""}<button class="btn ${s.accent ? "accent" : ""}">${s.next}</button></div>${step ? "" : `<div class="links"><button type="button" class="quiet" data-screen="${flow.exit[1]}">${flow.exit[0]}</button><button type="button" class="quiet">Cancelar</button></div>`}</form>`;
	document.title = `${text(s.title)} · Yimall`;
	converge(step / flow.total, false);
	if (direction) ([...document.querySelectorAll(".card .box input, .card .box select")].find((i) => i.offsetWidth) ?? $(".card h1")).focus({ preventScroll: true });
}

function finish() {
	const [title, help] = flow.done();
	$(".card").innerHTML = `<div class="view" data-dir="1" role="status" style="justify-content:center"><h1 tabindex="-1">${escape(title)}</h1><p class="help">${help}</p>${flow === FLOWS.signup ? '<div class="actions" style="margin-top:0"><button class="btn" data-screen="signin">Iniciar sesión</button></div>' : ""}</div>`;
	converge(1, true);
	$(".card h1").focus({ preventScroll: true });
}

const CHANGES = {
	profile: ["Edita tus datos", "", () => field({ name: "a", label: "Nombre", value: "Ana" }) + field({ name: "b", label: "Apellidos", value: "Restrepo Gil" }) + field({ name: "c", label: "Alias (opcional)", value: "ana.r" }), "Guardar"],
	email: ["Cambia tu correo", "Ahora usas ana@example.com. Seguirá activo hasta que confirmes el nuevo.", () => field({ name: "a", label: "Correo nuevo", type: "email", mode: "email" }), "Enviar código"],
	password: ["Cambia tu contraseña", "Se cerrarán todas tus sesiones, también esta.", () => field({ name: "a", label: "Contraseña nueva", type: "password", extra: show }), "Cambiar contraseña"],
	access: ["¿Retirar el acceso de Rutas?", "Dejará de ver tus datos. Podrás volver a permitirlo cuando la uses.", () => "", "Retirar acceso"],
	remove: ["¿Borrar tu cuenta?", "Desde hoy no podrás entrar en las aplicaciones de Yimall. Hasta el 31 de enero de 2027 puedes recuperarla con el enlace que te enviaremos por correo. Después se eliminan tus datos.", () => "", "Borrar mi cuenta", "danger"],
};

const SCREENS = {
	signin: () => { data = { email: "", password: "" }; step = 0; flow = FLOWS.signin; stage(`${symbol()}<p>${flow.side}</p>`, "Yimall"); draw(); },
	signup: () => { data = { email: "", password: "", given: "", family: "", day: "", month: "", year: "" }; step = 0; flow = FLOWS.signup; stage(`${symbol()}<p>${flow.side}</p>`, "Yimall"); draw(); },
	consent: () => {
		stage(`<div class="pair" aria-hidden="true"><div class="tile app">R</div><div class="tile me"><svg viewBox="0 0 1430 2053"><path d="${PIECES.base}${PIECES.block}${PIECES.arch}"/></svg></div></div><p>Puedes retirar este acceso cuando quieras desde «Mi cuenta».</p>`, "Rutas y Yimall");
		$(".card").innerHTML = '<div class="view"><h1 tabindex="-1">Rutas quiere acceder a tu cuenta</h1><p class="help">Es una aplicación de terceros: no es de Yimall. Si lo permites, tendrá:</p><ul class="perms"><li>Acceso a tu perfil: nombre, nombre de usuario y fecha de nacimiento</li><li>Acceso a tu correo electrónico y a si está verificado</li><li>Acceso cuando no estás presente</li></ul><div class="actions"><button class="btn soft">Cancelar</button><button class="btn">Permitir</button></div><div class="links"><button class="quiet">Política de privacidad</button><button class="quiet">Condiciones del servicio</button></div></div>';
	},
	account: () => {
		app.innerHTML = `<header class="bar glass">${logo}<button class="quiet">Cerrar sesión</button></header><main class="account"><div class="bento">
<section class="cell lead mesh"><svg viewBox="518 727 395 395" aria-hidden="true"><path d="${PIECES.block}"/></svg><h1>Hola, Ana</h1><dl><div><dt>Nombre</dt><dd>Ana Restrepo Gil</dd></div><div><dt>Alias</dt><dd>ana.r</dd></div><div><dt>Nacimiento</dt><dd>14 de marzo de 1994</dd></div><div><dt>Teléfono</dt><dd>+57 300 555 0100</dd></div></dl><button class="btn soft" data-change="profile">Editar mis datos</button></section>
<section class="cell"><h2>Correo</h2><p>ana@example.com</p><button class="btn soft" data-change="email">Cambiar</button></section>
<section class="cell"><h2>Contraseña</h2><p>Al cambiarla se cierran todas tus sesiones.</p><button class="btn soft" data-change="password">Cambiar</button></section>
<section class="cell wide"><h2>Aplicaciones con acceso</h2><div class="appline"><span class="tile app" aria-hidden="true">R</span><div><strong>Rutas</strong><p>Perfil y correo, desde el 1 de enero de 2027</p></div><button class="quiet" data-change="access">Retirar</button></div></section>
<section class="cell slim"><div><h2>Borrar la cuenta</h2><p>Tendrás 30 días para arrepentirte.</p></div><button class="btn soft" data-change="remove">Borrar mi cuenta</button></section></div></main><dialog aria-labelledby="dialog-title"></dialog>`;
		document.title = "Mi cuenta · Yimall";
		liquid($(".bar"));
	},
};

function open(name) {
	for (const b of document.querySelectorAll(".picker [data-screen]")) b.setAttribute("aria-pressed", b.dataset.screen === name);
	history.replaceState(null, "", `#${name}`);
	SCREENS[name]();
	scrollTo(0, 0);
}

document.addEventListener("submit", (event) => {
	event.preventDefault();
	if (event.target.closest("dialog")) return event.target.closest("dialog").close();
	const values = Object.fromEntries(new FormData(event.target));
	const problems = flow.steps[step].check(values);
	for (const e of document.querySelectorAll(".card .error")) e.textContent = "";
	for (const b of document.querySelectorAll(".card .bad")) b.classList.remove("bad");
	if (problems) {
		for (const [name, message] of Object.entries(problems)) {
			if (name === "focus") { const s = $(`#${message}`); s.closest(".box").classList.add("bad"); s.setAttribute("aria-invalid", "true"); s.focus(); continue; }
			if (name === "clear") { $(`#${message}`).value = ""; continue; }
			$(`#${name}-error`).textContent = message;
			const input = $(`.card .field [name=${name}], .card [name=${name}]`);
			if (!input) continue;
			input.closest(".box")?.classList.add("bad"); input.setAttribute("aria-invalid", "true"); input.focus();
		}
		return;
	}
	Object.assign(data, values);
	// A password manager filled both: one step less.
	if (flow === FLOWS.signin && step === 0 && values.password) step++;
	if (++step === flow.steps.length) finish(); else draw(1);
});
document.addEventListener("click", ({ target }) => {
	const b = target.closest("button"); if (!b) return;
	if (b.dataset.screen) open(b.dataset.screen);
	else if (b.dataset.go) { step = b.dataset.go === "back" ? step - 1 : +b.dataset.go; draw(-1); }
	else if ("extra" in b.dataset) { b.nextElementSibling.hidden = false; b.hidden = true; $("#alias").focus(); }
	else if ("show" in b.dataset) { const i = b.parentElement.querySelector("input"); const hidden = i.type === "password"; i.type = hidden ? "text" : "password"; b.textContent = hidden ? "Ocultar" : "Mostrar"; b.setAttribute("aria-label", `${b.textContent} la contraseña`); }
	else if (b.dataset.change) { const [title, help, body, action, kind = ""] = CHANGES[b.dataset.change]; const d = $("dialog"); d.innerHTML = `<form class="view"><h1 id="dialog-title">${title}</h1><p class="help">${help}</p><div class="fields">${body()}</div><div class="actions"><button type="button" class="btn soft" data-close>Cancelar</button><button class="btn ${kind}">${action}</button></div></form>`; d.showModal(); }
	else if ("close" in b.dataset) b.closest("dialog").close();
	else if (b.id === "theme") document.documentElement.classList.toggle("dark");
});
document.addEventListener("input", ({ target }) => {
	if (target.name === "password") document.querySelectorAll(".rules li").forEach((li, i) => li.classList.toggle("ok", RULES[i][1](target.value)));
	// Correcting a field removes its message at once.
	const group = target.closest("fieldset") ?? target.closest(".field") ?? target.closest("div");
	for (const b of group.querySelectorAll(".bad")) b.classList.remove("bad");
	for (const i of group.querySelectorAll("[aria-invalid]")) i.removeAttribute("aria-invalid");
	for (const e of group.querySelectorAll(".error")) e.textContent = "";
	if (target.name === "month" || target.name === "year") {
		// February has no 30th: the list of days follows the month and the year.
		const day = $("#day"), last = daysIn({ month: $("#month").value, year: $("#year").value }), chosen = Math.min(day.value || 0, last);
		while (day.options.length - 1 > last) day.remove(day.options.length - 1);
		for (let n = day.options.length; n <= last; n++) day.add(new Option(n, n));
		if (chosen) day.value = chosen;
	}
});

/** Refraction at the edge of the glass, where the browser can draw it. An enhancement: the design is complete without it. */
function liquid(el) {
	if (!navigator.userAgentData?.brands.some((b) => b.brand === "Chromium") || matchMedia("(max-width: 860px)").matches && !el.classList.contains("bar")) return;
	const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight), r = Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius), h / 2), EDGE = 20;
	const c = Object.assign(document.createElement("canvas"), { width: w, height: h }), g = c.getContext("2d"), img = g.createImageData(w, h);
	for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
		const qx = Math.max(r - x, x - (w - 1 - r), 0) * (x < w / 2 ? -1 : 1), qy = Math.max(r - y, y - (h - 1 - r), 0) * (y < h / 2 ? -1 : 1);
		const l = Math.hypot(qx, qy) || 1, d = r - l, k = d < EDGE ? (1 - Math.max(d, 0) / EDGE) ** 2 : 0, i = (y * w + x) * 4;
		img.data.set([128 - (127 * k * qx) / l, 128 - (127 * k * qy) / l, 128, 255], i);
	}
	g.putImageData(img, 0, 0);
	$("#filters").innerHTML = `<filter id="liquid" x="0" y="0" width="${w}" height="${h}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feImage href="${c.toDataURL()}" width="${w}" height="${h}" result="m"/><feDisplacementMap in="SourceGraphic" in2="m" scale="40" xChannelSelector="R" yChannelSelector="G"/></filter>`;
	el.style.setProperty("--liquid", "url(#liquid)");
	el.classList.add("liquid");
}

document.documentElement.classList.toggle("dark", /dark/.test(location.search) || (!/light/.test(location.search) && matchMedia("(prefers-color-scheme: dark)").matches));
open(SCREENS[location.hash.slice(1)] ? location.hash.slice(1) : "signin");
