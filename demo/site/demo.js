'use strict';

const copy = {
  intro: ['Try a FIELD handoff in a simulated event.', 'Prueba un handoff del FIELD en un evento simulado.'],
  restart: ['Start over', 'Empezar de nuevo'],
  timing: ['45-second MATCHES · about 2 minutes per cycle', 'MATCHES de 45 segundos · unos 2 minutos por ciclo'],
  repo: ['Repository', 'Repositorio'],
  guide: ['Use it at your event', 'Úsalo en tu evento'],
  feedback: ['Send feedback', 'Enviar comentarios'],
  opening: ['Loading the demo…', 'Cargando la demo…'],
  error: ['The demo could not start. Reload the page to try again.', 'La demo no pudo iniciar. Recarga la página para intentarlo de nuevo.'],
  opening_check: ['finish BLUE 2, then tap Handoff to HR', 'termina BLUE 2 y toca Handoff a HR'],
  check: ['finish the station checklist', 'completa el checklist de estaciones'],
  reset: ['mark FIELD reset complete', 'marca el reset del FIELD completo'],
  entry: ['mark the teams on the FIELD', 'marca Equipos en cancha'],
  handoff: ['tap Handoff to HR', 'toca Handoff a HR'],
  start: ['waiting for START', 'esperando el START'],
  release: ['tap MATCH finished when play ends', 'toca MATCH terminado cuando acabe el juego'],
  return: ['respond to the FIELD return request', 'responde a la solicitud de devolución del FIELD'],
  field: ['confirm who has the FIELD', 'confirma quién tiene el FIELD'],
  commit: ['waiting for COMMIT', 'esperando el COMMIT'],
  post: ['waiting for the score to be POSTED', 'esperando que se publique el marcador'],
  load: ['waiting for the next MATCH', 'esperando el siguiente MATCH'],
  issue: ['report a CSA ISSUE on BLUE 2', 'reporta un ISSUE de CSA en BLUE 2'],
  resolve: ['resolve the USB-C ISSUE on BLUE 2', 'cierra el ISSUE de USB-C en BLUE 2'],
  review: ['check the station with an open ISSUE or flag', 'revisa la estación con un ISSUE o aviso pendiente'],
  complete: ['The last MATCH is POSTED.', 'Se publicó el marcador del último MATCH.'],
  held: ['your turn', 'te toca'],
};

const frames = [...document.querySelectorAll('iframe[data-role]')];
const languageButtons = [...document.querySelectorAll('[data-lang]')];
const changes = new EventTarget();
const restart = document.querySelector('#restart');
const hint = document.querySelector('#hint');
const queryLanguage = new URLSearchParams(location.search).get('lang');
let lang = ['en', 'es'].includes(queryLanguage) ? queryLanguage : navigator.language.startsWith('es') ? 'es' : 'en';
let waiting = { step: 'opening' };
let revision;
let wasm;
const encode = new TextEncoder();
const decode = new TextDecoder();

const local = key => copy[key][lang === 'es' ? 1 : 0];

function showHint() {
  const role = frames.find(frame => frame.dataset.role === waiting.role)?.title
    || ({ FIELD_SUPERVISOR: 'Field Supervisor' })[waiting.role]
    || 'FTC Live';
  hint.textContent = ['opening', 'error', 'complete'].includes(waiting.step) ? local(waiting.step)
    : `${waiting.label} · ${role}: ${local(waiting.step)}${waiting.held ? ` (${local('held')})` : ''}`;
}

function showLanguage() {
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll('[data-copy]')) el.textContent = local(el.dataset.copy);
  for (const button of languageButtons) button.setAttribute('aria-pressed', String(button.dataset.lang === lang));
  document.querySelector('.demo-controls .language-toggle').setAttribute('aria-label', lang === 'es' ? 'Idioma' : 'Language');
  document.querySelector('#event-guide').href = 'https://github.com/joaquinrog/ftc-fieldops/' + (lang === 'es'
    ? 'blob/main/README.es.md#úsalo-en-tu-evento' : '#use-it-at-your-event');
  showHint();
}

window.demoLanguage = () => lang;
window.demoSetLanguage = choice => {
  if (!['es', 'en'].includes(choice) || choice === lang) return;
  lang = choice;
  const url = new URL(location.href);
  url.searchParams.set('lang', lang);
  history.replaceState(null, '', url);
  showLanguage();
  for (const frame of frames) frame.contentWindow.demoSetLanguage?.(lang);
};

function call(request) {
  const bytes = encode.encode(JSON.stringify(request));
  const input = wasm.input(bytes.length);
  new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes);
  const output = wasm.call(Date.now());
  const answer = JSON.parse(decode.decode(new Uint8Array(wasm.memory.buffer, output, wasm.output_len())));
  if (answer.revision !== revision) {
    revision = answer.revision;
    changes.dispatchEvent(new Event('change'));
  }
  return answer;
}

function waitForChange(ms, signal) {
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(finish, ms);
    changes.addEventListener('change', finish);
    signal?.addEventListener('abort', abort);
    function cleanup() {
      clearTimeout(timeout);
      changes.removeEventListener('change', finish);
      signal?.removeEventListener('abort', abort);
    }
    function finish() { cleanup(); resolve(); }
    function abort() { cleanup(); reject(signal.reason); }
    if (signal?.aborted) abort();
  });
}

window.demoRequest = async ({ wait, ...request }, signal) => {
  const deadline = performance.now() + Math.min(3, Math.max(0, wait || 0)) * 1000;
  for (;;) {
    signal?.throwIfAborted();
    const { status, data } = call({ op: 'api', ...request });
    const remaining = deadline - performance.now();
    if (status === 304 && remaining > 0) {
      await waitForChange(remaining, signal);
    } else {
      return new Response(status === 304 ? null : JSON.stringify(data), {
        status, headers: { 'Content-Type': 'application/json' },
      });
    }
  }
};

function open() {
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  const { status, data } = call({ op: 'open', timezone });
  if (status !== 200) throw new Error(data.error);
  waiting = data.waiting;
  showHint();
  for (const frame of frames) {
    // Query identity forces a fresh memory-only session even after the fragment was cleared.
    frame.src = `./app/?scene=${Date.now()}#k=${data.keys[frame.dataset.role]}`;
  }
}

const choices = [...document.querySelectorAll('[data-select]')];
for (const button of choices) {
  button.addEventListener('click', () => {
    document.querySelector('.demo-frames').dataset.active = button.dataset.select;
    for (const item of choices) item.setAttribute('aria-pressed', String(item === button));
  });
}
for (const button of languageButtons) button.addEventListener('click', () => window.demoSetLanguage(button.dataset.lang));
restart.addEventListener('click', open);

async function start() {
  showLanguage();
  try {
    const { instance } = await WebAssembly.instantiateStreaming(fetch('./fieldops_demo.wasm'));
    wasm = instance.exports;
    open();
    restart.disabled = false;
    setInterval(() => {
      waiting = call({ op: 'tick' }).data;
      showHint();
    }, 1000);
  } catch {
    waiting = { step: 'error' };
    showHint();
  }
}
start();
