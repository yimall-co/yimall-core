// Shared content and the three presentations of each page. Content is written once; presentations only compose it.
const Q = new URLSearchParams(location.search);
const page = Q.get('page') || 'home', device = Q.get('device') || 'mobile';
const launch = Q.get('state') === 'launch', form = Q.get('form');
const BRAND = '../../../brand/';
const ARCH = 'M1400.1 293.95c-46.97-119.36-165.05-253.84-344.01-287.42-21.15-3.97-210.21-36.24-368.34 91.1-137.24 110.53-171.41 267.13-170.77 340.11 .55 62.63 1.09 125.26 1.64 187.89 65.19-.23 130.38-.45 195.57-.68 41.9-.14 72.97-7.17 98.72-19.65 10.94-5.3 30.97-16.49 50.61-36.08 59.34-59.19 41.27-122 87.1-142.23 18.68-8.25 44.18-7.74 63.29 4.71 20.07 13.07 26.2 34.84 27.91 42.06l.03 955.13c0 59.74 48.43 108.17 108.17 108.17l279.86 .14c-3.62-482.53-5.76-851.84-.81-1070.88 .55-24.35 2.23-93.09-28.97-172.37Z';
const BASE = 'M1429.07 1642.06h-349.4c-8.15 .42-19.46 .4-32.69-1.61-10.41-1.58-57.77-8.78-92.17-46.09-32.36-35.1-36.66-79.01-41.26-123.26-1.91-18.35-1.68-32.1-1.61-38.05 .58-49.95 .8-115.84 .54-208.73-55.55-.09-111.11-.18-166.66-.27-24.45-.59-111.62 .24-170.95 63.23-21.49 22.82-37.2 47.22-46.53 74.54-9.31 27.24-9.8 49.86-10.01 63.09-1.48 92.96-1.15 171.94-.79 216.63-13.47-.76-45.94-4.5-75.57-28.44-51.66-41.73-49.06-107.97-48.65-115.45 0 0-.38-3.34-.66-6.74-2.41-29.59-4.97-191.26-3.21-864.57-40.05-.23-80.11-.46-120.17-.69-52.33-.3-126.41 16.31-186.54 71.51C5.65 767.95 .52 869.26 0 895.89c.07 196.92 .14 393.84 .22 590.76-1.3 59.3 5.56 151.91 51.95 251.18 14.97 32.02 98.47 202.56 293.49 279.35 62.91 24.77 119.01 32.53 156.58 35.12 206.41 .32 412.82 .65 619.22 .97 31.33 .12 128.18-3.66 207.06-74.62 82.89-74.57 101.62-177.48 101.28-227.22-.25-36.46-.49-72.91-.74-109.37Z';
const BLOCK = 'M518.52 847.6v273.77c91.2 0 182.39 0 273.58 0 66.3 0 120.05-53.75 120.06-120.05 0-91.26 0-182.52 0-273.78h-273.6c-66.3 0-120.05 53.75-120.05 120.05z';

const T = {
	cta: 'Cuéntanos tu proyecto',
	h1: ['Construimos tu producto.', 'Contamos su historia.', 'Te ayudamos a venderlo.'],
	lead: 'Yimall reúne software, contenido y marketing en un solo equipo.',
	services: [
		{ id: 'software', name: 'Software', verb: 'Construir', text: 'Construimos aplicaciones y sistemas a tu medida.', d: BASE, box: '0 640 1430 1414', items: ['Aplicaciones web y móviles', 'Sistemas internos', 'Integraciones y automatización', 'Sitios web y tiendas'] },
		{ id: 'content', name: 'Contenido y video', verb: 'Contar', text: 'Contamos tu historia con guion, grabación y edición.', d: BLOCK, box: '518 727 395 395', items: ['Videos cortos para redes', 'Videos de producto', 'Animación y motion graphics', 'Textos y guiones'] },
		{ id: 'marketing', name: 'Marketing', verb: 'Vender', text: 'Hacemos que te encuentren y te elijan.', d: ARCH, box: '516 0 914 1510', items: ['Estrategia de lanzamiento', 'Gestión de redes sociales', 'Posicionamiento en buscadores'] }
	],
	// The entry offer needs the three lines at once
	launch: { id: 'launch', name: 'Las tres cosas', verb: 'Lanzar', d: `${BASE}${ARCH}${BLOCK}`, box: '0 0 1430 2053.3' }
};
const tag = '<span class="sample">Muestra</span>';
const link = (p, extra = '') => `?page=${p}&device=${device}${launch ? '&state=launch' : ''}${extra}`;
const piece = (s, fill) => `<svg class="piece" viewBox="${s.box}" aria-hidden="true"><path d="${s.d}" fill="${fill}"/></svg>`;
const code = ['pub struct Product {', '  name: Name,', '  owner: Client,', '}', '', 'impl Product {', '  pub fn build() {', '    let idea =', '      listen();', '    let plan =', '      design(idea);', '', '    test(&plan);', '    ship(plan)', '  }', '}'];
const symbol = () => `<svg class="symbol" viewBox="0 0 1430 2053" role="img" aria-label="Muestra de software, video y una campaña dentro del símbolo de Yimall">
<defs><clipPath id="ca"><path d="${ARCH}"/></clipPath><clipPath id="cb"><path d="${BASE}"/></clipPath><clipPath id="cc"><path d="${BLOCK}"/></clipPath></defs>
<g class="p b" style="--k:14"><g clip-path="url(#cb)"><rect width="1430" height="2053" fill="#402D63"/>${code.map((l, i) => `<text x="60" y="${860 + i * 58}">${l.replace(/&/g, '&amp;')}</text>`).join('')}</g></g>
<g class="p a" style="--k:26"><g clip-path="url(#ca)"><rect width="1430" height="1520" fill="#F5F1EB"/><text class="big" transform="translate(1335 1440) rotate(-90)">yimall.co</text></g></g>
<g class="p c" style="--k:42"><g clip-path="url(#cc)"><rect x="518" y="727" width="395" height="395" fill="#6F56A0"/><path d="M673 837V977L793 907Z" fill="#F5F1EB" stroke="#F5F1EB" stroke-width="22" stroke-linejoin="round"/><rect x="568" y="1045" width="294" height="14" rx="7" fill="#402D63"/><rect x="568" y="1045" width="120" height="14" rx="7" fill="#F5F1EB"/></g></g></svg>`;

const links = () => [['Servicios', link('home') + '#servicios'], ...(launch ? [] : [['Trabajo', link('home') + '#trabajo'], ['Productos', link('home') + '#productos']])];
const nav = () => device === 'mobile'
	? `<header class="top"><a class="home" href="${link('home')}"><img class="mark" src="${BRAND}isotype/svg/element-warm-white.svg" alt="Yimall" width="36" height="36"></a><div class="tools">${toggles()}${langs()}<button type="button" class="tog menu" aria-haspopup="dialog" aria-label="Menú">${icon('menu', 24)}</button></div></header>
<div class="bar glass off"><button class="btn menu" aria-haspopup="dialog">${icon('menu')}Menú</button><a class="btn light" href="#contacto">${T.cta}</a></div>
<dialog class="glass" aria-label="Menú"><div class="grip"></div><button type="button" class="tog close" aria-label="Cerrar">${icon('x', 24)}</button>${links().map(([t, h]) => `<a href="${h}">${t}</a>`).join('')}<a href="#">WhatsApp</a>${langs(true)}<div class="set">${toggles(true)}</div><a class="btn light" href="#contacto">${T.cta}</a></dialog>`
	: `<header>${device === 'tablet' ? `<div class="top"><a class="home" href="${link('home')}"><img class="mark" src="${BRAND}isotype/svg/element-warm-white.svg" alt="Yimall" width="36" height="36"></a></div>` : ''}<div class="nav glass">${device === 'desktop' ? `<a class="home" href="${link('home')}"><img class="mark" src="${BRAND}isotype/svg/element-warm-white.svg" alt="Yimall" width="36" height="36"></a>` : ''}<nav aria-label="Principal">${links().map(([t, h]) => `<a href="${h}">${t}</a>`).join('')}</nav><div class="end"><div class="tools">${toggles()}</div>${langs()}<a class="btn light" href="#contacto">${T.cta}</a></div></div></header>`;

const hero = () => `<section class="hero mesh"><div class="txt"><h1>${T.h1.map(l => `<span>${l}</span>`).join(' ')}</h1><p class="lead">${T.lead}</p><div class="cta"><a class="btn accent" href="#contacto">${T.cta}</a><a class="btn soft end" href="#${launch ? 'servicios' : 'trabajo'}">${launch ? 'Ver servicios' : 'Ver el trabajo'}${leaf('arrow-down')}</a></div></div><div class="art">${symbol()}</div></section>`;
// Demonstrations: abstract samples of what each line delivers. Pieces marked "part" arrive once and lock into place.
const demo = [
	`<div class="demo app" aria-hidden="true"><div class="pane"><div class="side part" style="--fx:-60px"><i></i><i></i><i></i><i></i></div><div class="main"><div class="row part" style="--fy:-40px"><i></i><i></i></div><div class="tiles"><i class="part" style="--fy:60px"></i><i class="part" style="--fy:90px"></i><i class="part" style="--fx:80px"></i></div></div></div></div>`,
	`<div class="demo cut" aria-hidden="true"><svg viewBox="518 727 395 395"><path d="${BLOCK}" fill="#6F56A0"/><path d="M673 855V995L793 925Z" fill="#F5F1EB" stroke="#F5F1EB" stroke-width="22" stroke-linejoin="round"/></svg><div class="line"><i class="part" style="--fx:-60px"></i><i class="part" style="--fy:40px"></i><i class="part" style="--fx:60px"></i></div></div>`,
	`<div class="demo find" aria-hidden="true"><svg viewBox="516 0 914 1510"><path d="${ARCH}" fill="#DDD4EC"/></svg><div class="results"><i></i><i class="best part" style="--fy:72px"></i><i></i><i></i></div></div>`
];
const services = () => `<section id="servicios"><h2>Lanzamos tu producto digital</h2><p class="lead" style="margin-top:20px">Un solo equipo construye el software, produce el contenido y prepara la salida. También puedes contratar cada servicio por separado.</p><div class="bento services">${T.services.map((s, i) => `<a class="cell ${['first deep', 'med', ''][i]}" href="${link('service', '&id=' + s.id)}">${i ? '' : `<span class="drift" aria-hidden="true"></span>${piece(s, '#402D63')}`}<div class="copy"><span class="verb">${s.verb}</span><h3>${s.name}</h3><p>${s.text}</p><ul class="gets">${s.items.map(x => `<li>${x}</li>`).join('')}</ul></div>${demo[i]}<span class="go">${leaf('arrow-right')}Ver ${s.name.toLowerCase()}</span></a>`).join('')}</div></section>`;
const art = i => [`<svg viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="1600" height="900" fill="#402D63"/><rect x="420" y="150" width="980" height="900" rx="28" fill="#F5F1EB"/><rect x="480" y="220" width="260" height="28" rx="14" fill="#1C0832"/><rect x="480" y="300" width="400" height="260" rx="20" fill="#DDD4EC"/><rect x="910" y="300" width="430" height="260" rx="20" fill="#fff"/><path d="M940 520L1040 450L1130 480L1310 350" fill="none" stroke="#6F56A0" stroke-width="12" stroke-linecap="round" stroke-linejoin="round"/><rect x="480" y="600" width="860" height="60" rx="12" fill="#fff"/><rect x="480" y="690" width="860" height="60" rx="12" fill="#fff"/></svg>`,
	`<svg viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="1600" height="900" fill="#1C0832"/><g transform="translate(420 -60) scale(.95)"><path d="${ARCH}" fill="#402D63"/></g><circle cx="800" cy="450" r="92" fill="#F5F1EB"/><path d="M772 402V498L852 450Z" fill="#1C0832" stroke="#1C0832" stroke-width="10" stroke-linejoin="round"/></svg>`][i];
const work = () => launch ? '' : `<section id="trabajo"><div class="head"><h2>Trabajo seleccionado</h2>${tag}</div>${[['Nombre del caso', 'Software. Una línea sobre el resultado real.'], ['Nombre del caso', 'Contenido y video. Una línea sobre el resultado real.']].map(([t, d], i) => `<a class="case" href="${link('case')}"><div class="media">${art(i)}</div><span class="cap"><span><h3>${t}</h3><p>${d}</p></span>${leaf('arrow-up-right')}</span></a>`).join('')}</section>`;
const products = () => launch ? '' : `<section id="productos"><div class="head"><h2>Productos de la casa</h2>${tag}</div><div class="bento products">${['A', 'B', 'C'].map((n, i) => `<div class="cell${i ? '' : ' first med'}"><div class="icon"></div><h3>Producto ${n}</h3><p>Qué hace, en una sola línea.</p><span class="of">de Yimall</span></div>`).join('')}</div></section>`;
const contact = sel => `<section id="contacto" class="mesh contact" data-sel="${sel || ''}"><div class="aside"><h2>${T.cta}</h2><p class="lead">Cinco preguntas cortas. Con cada respuesta, una pieza más cerca.</p>${device === 'desktop' ? buildSymbol('large') : ''}<a class="btn soft" href="#">${leaf('message-circle')}Prefiero WhatsApp</a></div><form class="stepper" novalidate>${device === 'desktop' ? '' : buildSymbol('small')}<div class="panel"></div></form></section>`;
const footer = () => `<footer><img src="${BRAND}logo-versions/svg/logo-horizontal-warm-white.svg" alt="Yimall"><div class="talk"><a class="btn soft" href="mailto:hola@yimall.co">${leaf('mail')}hola@yimall.co</a><a class="btn soft" href="#">${leaf('message-circle')}WhatsApp</a></div><div class="fine"><a href="#">Política de datos</a><a href="#">Términos de uso</a>${page === 'home' ? '<button type="button" data-replay>Repetir la intro</button>' : ''}${langs(true)}</div></footer>`;

const pages = {
	home: () => hero() + services() + work() + products() + contact(),
	service: () => { const s = T.services.find(x => x.id === Q.get('id')) || T.services[0]; return `<section class="inner mesh">${piece(s, '#6F56A0')}<span class="verb" style="display:block">${s.verb}</span><h1>${s.name}</h1><p class="lead">${s.text}</p><a class="btn accent" href="#contacto">${T.cta}</a></section><section><div class="head"><h2>Lo que entregamos</h2></div><ul class="list">${s.items.map(i => `<li>${i}</li>`).join('')}</ul></section>${contact(s.id)}`; },
	case: () => `<section class="inner mesh">${tag}<h1 style="margin-top:20px">Nombre del caso</h1><p class="lead">Una línea sobre el resultado real. Software y marketing.</p></section><section class="full"><div class="media">${art(0)}</div></section><section class="facts">${[['El problema', 'Qué necesitaba el cliente y por qué.'], ['Lo que hicimos', 'Qué construimos, contamos o vendimos.'], ['El resultado', 'Un dato real y verificable, con autorización.']].map(([t, d]) => `<div><h3>${t}</h3><p style="margin-top:12px">${d}</p></div>`).join('')}</section>${contact()}`,
	404: () => `<section class="inner mesh" style="min-height:620px"><h1>Esta página no existe</h1><p class="lead">Puede que la dirección haya cambiado.</p><a class="btn accent" href="${link('home')}">Ir al inicio</a></section>`
};
document.body.className = device;
document.body.innerHTML = nav() + `<main>${pages[page]()}</main>` + footer();

paint();
setupStepper(document.querySelector('#contacto')?.dataset.sel);
if (page === 'home' && (Q.get('intro') === '1' || (Q.get('intro') !== '0' && !location.hash && !store.get('yimall-intro')))) playIntro();

const dialog = document.querySelector('dialog');
if (dialog) {
	document.querySelectorAll('.menu').forEach(b => b.onclick = () => dialog.showModal());
	dialog.onclick = e => { if (e.target === dialog || e.target.closest('a:not([data-lang]),.close')) dialog.close(); };
	const bar = document.querySelector('.bar'), first = document.querySelector('main>section'), end = document.querySelector('#contacto');
	const on = new Set([first]);
	const io = new IntersectionObserver(es => { es.forEach(e => e.isIntersecting ? on.add(e.target) : on.delete(e.target)); bar.classList.toggle('off', on.size > 0); }, { rootMargin: '-25% 0px -25% 0px' });
	[first, end].forEach(x => x && io.observe(x));
}
if (dialog && Q.has('menu')) dialog.showModal();
// Content is rendered by script, so the initial anchor has to be applied by hand
if (location.hash) document.querySelector(location.hash)?.scrollIntoView({ behavior: 'instant' });
const art3d = document.querySelector('.symbol');
if (art3d && matchMedia('(hover:hover) and (pointer:fine)').matches) {
	document.querySelector('.hero').onpointermove = e => { if (!prefs.motion) return; art3d.style.setProperty('--dx', (e.clientX / innerWidth - .5) * 2); art3d.style.setProperty('--dy', (e.clientY / innerHeight - .5) * 2); };
}
