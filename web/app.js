'use strict';

// FTC FieldOps SPA (API v2.2) — plain ES2020, zero dependencies, CSP default-src 'self'

const ISSUE_CATEGORIES = [
  { id: 'REINSPECTION', label: 'reinspection', desc: 'reinspectionHelp' },
  { id: 'FIELD_DAMAGE', label: 'fieldDamage', desc: 'fieldDamageHelp' },
  { id: 'ELECTRICAL', label: 'electrical', desc: 'electricalHelp' },
  { id: 'CSA', label: 'forCsa', desc: 'csaHelp' },
  { id: 'OTHER', label: 'other', desc: 'otherHelp' },
];

// ---------- Issue photos (stored only on the FTA laptop; FTA + that FIELD's FTAA see them) ----------
const PHOTO_MAX_SIDE = 2560; // Keep photos sharp: do not downscale more than needed

async function preparePhoto(file) {
  try {
    const bmp = await createImageBitmap(file, { imageOrientation: 'from-image' });
    const scale = Math.min(1, PHOTO_MAX_SIDE / Math.max(bmp.width, bmp.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(bmp.width * scale);
    canvas.height = Math.round(bmp.height * scale);
    canvas.getContext('2d').drawImage(bmp, 0, 0, canvas.width, canvas.height);
    if (bmp.close) bmp.close();
    return await new Promise((ok, fail) => canvas.toBlob(b => (b ? ok(b) : fail(new Error('foto'))), 'image/jpeg', 0.9));
  } catch {
    if (file.type === 'image/jpeg') return file;
    throw new Error(t('photoReadError'));
  }
}

async function uploadPhoto(blob) {
  const res = await fetch('/api/v1/photo', {
    method: 'POST', body: blob, signal: AbortSignal.timeout(90000),
    headers: { Authorization: 'Bearer ' + state.key, 'Content-Type': 'image/jpeg' },
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok || !data.photo) throw new Error(st(data.error) || t('photoUploadStatus', { status: res.status }));
  return data.photo;
}

async function attachPhotos(fieldId, issueId, files) {
  let done = 0;
  for (const file of files) {
    try {
      showToast(t('uploadingPhoto', { number: done + 1, count: files.length }), '', 0);
      const photo = await uploadPhoto(await preparePhoto(file));
      await sendAction('photo_add', { field: fieldId, issue: issueId, photo });
      done += 1;
    } catch (err) {
      showToast(err.message || t('photoUploadError'), 'err', 5000);
      return;
    }
  }
  showToast(done === 1 ? t('photoSaved') : t('photosSaved', { count: done }), 'ok', 1800);
}

// A label wrapping a hidden file input: on phones it offers camera or gallery.
function photoButton(onFiles, label = t('photoButton'), cls = 'linkbtn') {
  return h('label', { class: cls + ' photo-btn' },
    label,
    h('input', {
      type: 'file', accept: 'image/*', multiple: true, class: 'file-hidden', 'aria-label': t('addPhoto'),
      onChange: e => {
        const files = [...(e.target.files || [])];
        e.target.value = '';
        if (files.length) onFiles(files);
      },
    }));
}

function photoUrl(id) {
  if (!state.photoUrls) state.photoUrls = {};
  const cached = state.photoUrls[id];
  if (cached) return cached;
  state.photoUrls[id] = 'loading';
  fetch(`/api/v1/photo/${encodeURIComponent(state.eventId)}/${encodeURIComponent(id)}`, {
    headers: { Authorization: 'Bearer ' + state.key }, signal: AbortSignal.timeout(30000),
  }).then(r => (r.ok ? r.blob() : Promise.reject(new Error(String(r.status)))))
    .then(b => { state.photoUrls[id] = URL.createObjectURL(b); render(); })
    .catch(() => { state.photoUrls[id] = 'error'; render(); });
  return 'loading';
}

function photoThumbs(issue) {
  const photos = issue?.photos || [];
  if (!photos.length) return null;
  return h('div', { class: 'thumbs' }, photos.map(p => {
    const url = photoUrl(p.id);
    if (url === 'loading') return h('span', { class: 'thumb wait', text: '…' });
    if (url === 'error') return h('span', { class: 'thumb wait', text: '✕' });
    return h('img', { class: 'thumb', src: url, alt: t('photoBy', { name: p.by }), onClick: () => { state.photoView = url; render(); } });
  }));
}

// «Reportar robot»: pick from the event's teams (Nexus schedule + FIELDs); type to filter.
// Without a list (Nexus down) the box accepts any number.
function renderTeamPicker(is) {
  const all = state.snap?.teams || [];
  const q = String(is.teamFilter || '').trim();
  const shown = q ? all.filter(t => t.includes(q)) : all;
  const onField = new Map();
  for (const f of state.snap?.fields || []) {
    (f.current?.stations || []).forEach((st, i) => { if (st.team) onField.set(st.team, `${f.name} · ${STATION_NAMES[i]}`); });
  }
  return h('div', { class: 'team-pick' },
    h('input', {
      class: 'input mono h54 mt', value: all.length ? (is.teamFilter || '') : (is.team || ''),
      placeholder: all.length ? t('searchTeams', { count: all.length }) : t('teamNumber'),
      inputmode: 'numeric', autocomplete: 'off', 'aria-label': t('teamNumber'),
      onInput: e => {
        if (all.length) {
          is.teamFilter = e.target.value;
          const exact = all.filter(t => t.includes(e.target.value.trim()));
          if (exact.length === 1) is.team = exact[0];
        } else {
          is.team = e.target.value;
        }
        render();
      },
    }),
    all.length
      ? h('div', { class: 'team-grid' }, shown.map(t => h('button', {
          class: 'team-btn mono' + (is.team === t ? ' on' : ''), type: 'button',
          onClick: () => { is.team = t; render(); },
        }, h('b', { text: t }), onField.has(t) ? h('small', { text: onField.get(t) }) : null)))
      : null,
    all.length && !shown.length ? h('p', { class: 'cite', text: t('noMatchingTeams') }) : null,
    is.team ? h('p', { class: 'team-chosen', text: t('selectedTeam', { team: is.team, location: onField.has(is.team) ? t('atField') + onField.get(is.team) : t('inPits') }) }) : null
  );
}

// Quick picks for a FIELD problem (FTA request, 28-nov). Free text still allowed.
// Seen only by the FTAA of that FIELD and the FTA (not on the TV).
const FIELD_PROBLEMS = ['hiveMisaligned', 'looseTensioners', 'looseOrBrokenPart', 'misplacedElement'];

// FIELD problem priority (FTA request, 28-nov).
const PRIORITIES = [
  { id: 'HIGH', label: 'highPriority', desc: 'highPriorityHelp' },
  { id: 'MEDIUM', label: 'mediumPriority', desc: 'mediumPriorityHelp' },
  { id: 'LOW', label: 'lowPriority', desc: 'lowPriorityHelp' },
];
const PRIORITY_RANK = { HIGH: 0, MEDIUM: 1, LOW: 2 };
function priorityLabel(p) {
  const x = PRIORITIES.find(q => q.id === p);
  return x ? `${t(x.label).toUpperCase()} · ${t(x.desc).toLowerCase()}` : t('unclassified');
}
function prioritySeg(current, onPick, compact = false) {
  return h('div', { class: 'prio-seg' + (compact ? ' compact' : '') }, PRIORITIES.map(q => h('button', {
    class: `prio ${q.id.toLowerCase()}` + (current === q.id ? ' on' : ''), type: 'button',
    text: compact ? t(q.label) : `${t(q.label)} · ${t(q.desc)}`,
    onClick: () => onPick(current === q.id ? null : q.id),
  })));
}

// Open FIELD-level problems (no team) of a FIELD: HIGH first, then newest.
function openFieldProblems(f) {
  return (f?.issues || []).filter(is => is.category === 'FIELD_DAMAGE' && (is.station === null || is.station === undefined) && !is.closed)
    .reverse().sort((a, b) => (PRIORITY_RANK[a.priority] ?? 3) - (PRIORITY_RANK[b.priority] ?? 3));
}
function fieldProblemText(is) {
  return is.observations?.[0]?.text || t('fieldDamage');
}
function openFieldProblemSheet(f, lockField = false) {
  state.issueSheet = {
    fieldId: f?.id, attemptId: f?.current?.id, stationIdx: null, team: null,
    stationLabel: f?.name || 'FIELD', category: 'FIELD_DAMAGE', text: '', fieldDamageOnly: true, lockField,
  };
  render();
}
function fieldProblemButton(f, cls = 'ghost') {
  if (!f?.current) return null; // the report hangs on the MATCH loaded on that FIELD
  return h('button', { class: cls + ' fp-btn', type: 'button', text: t('fieldProblemButton'), onClick: () => openFieldProblemSheet(f, true) });
}

const CATEGORY_KEYS = Object.fromEntries(ISSUE_CATEGORIES.map(c => [c.id, c.label]));
function categoryLabel(category) {
  return CATEGORY_KEYS[category] ? t(CATEGORY_KEYS[category]) : category;
}
const STATION_NAMES = ['RED 1', 'RED 2', 'BLUE 1', 'BLUE 2'];
const RESET_LETTERS = ['A', 'B', 'C', 'D', 'E'];

const state = {
  key: readStorage('fta.key') || '',
  user: null,
  eventId: null,
  snap: null,
  users: [],
  lastGoodPollAt: 0,
  lastSnapReceivedAt: 0,
  stale: false,
  busy: false,
  pendingOps: [],            // checklist marks shown immediately, not yet confirmed by the server
  quickQueue: Promise.resolve(),
  pollTimer: null,
  tickTimer: null,
  toastTimer: null,

  // Local UI navigation / modal state
  ftaTab: 'fields',          // 'fields' | 'log' | 'users' | 'checklists' | 'settings'
  fsTab: 'reset',            // 'reset' | 'long'
  fsFieldIdx: 0,
  tabletStation: null,       // { fieldId, stationIdx } or null
  tabletSessionMode: false,
  tabletSessionDismissed: false,
  expandedParents: {},       // { [key]: bool }
  detailSheet: null,         // { fieldId, stationIdx?, itemId, kind: 'short'|'reset'|'long', label, detail, ref, state }
  issueSheet: null,          // { fieldId, stationIdx, team, stationLabel, category, text, fieldDamageOnly }
  noteSheet: null,           // { team, text }
  confirmModal: null,        // { fieldId, otherName, otherLabel, startedAt }
  editMatchModal: null,      // { fieldId, attemptId, label, teams: [4] }
  selectedQrUser: null,      // { id, name, role, field, blobUrl }
  confirmRevokeId: null,
  expandedEditLong: {},
  newUserRole: 'FTAA',
  newUserFields: null,       // FIELD ids picked for a new FTAA; null = default
  newUserName: '',
  loginNotice: null,         // { name, roleLabel }
  checklistDraft: null,      // { short: [...], long: [...] }
  settingsDraft: null,
  backupInfo: null,

  cycle: null,               // FTA only: answer of /api/v1/cycle with `at`, or null without data
  cycleSounded: null,        // cycles whose alarm already sounded
  cyclePart: {},             // { [fieldId]: 'Q8 START' } late part chosen to mark its reason
};

const appEl = document.getElementById('app');
const toastEl = document.getElementById('toast');
const modalRoot = document.getElementById('modal-root');

// ---------- DOM helpers (no inline style attributes) ----------
function h(tag, attrs, ...children) {
  const node = document.createElement(tag);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined || v === false) continue;
      if (k === 'class') node.className = v;
      else if (k === 'text') node.textContent = String(v);
      else if (k.startsWith('on') && typeof v === 'function') {
        setHandler(node, k.slice(2).toLowerCase(), v);
      } else if (k === 'disabled' && v === true) {
        node.disabled = true;
      } else if (k === 'value') {
        node.value = String(v);
        node.__v = String(v);
      } else {
        node.setAttribute(k, String(v));
      }
    }
  }
  for (const c of children.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    node.append(typeof c === 'string' || typeof c === 'number' ? document.createTextNode(String(c)) : c);
  }
  return node;
}

// One listener per event type that calls the node's current handler, so morph() can swap handlers.
function setHandler(node, type, fn) {
  if (!node.__h) node.__h = {};
  if (!(type in node.__h)) node.addEventListener(type, e => { const f = node.__h[type]; if (f) f(e); });
  node.__h[type] = fn;
}

// Update the live DOM in place to match a freshly rendered tree. Keeps the nodes the user is
// touching (no lost taps, no scroll jumps, no flicker) and lets CSS transitions run.
function morph(from, to) {
  if (from.nodeType !== to.nodeType || from.nodeName !== to.nodeName) { from.replaceWith(to); return; }
  if (from.nodeType === Node.TEXT_NODE || from.nodeType === Node.COMMENT_NODE) {
    if (from.nodeValue !== to.nodeValue) from.nodeValue = to.nodeValue;
    return;
  }
  if (from.nodeType !== Node.ELEMENT_NODE) { from.replaceWith(to); return; }
  // style goes through CSSOM: the CSP forbids writing inline style attributes.
  for (const a of [...from.attributes]) if (a.name !== 'style' && !to.hasAttribute(a.name)) from.removeAttribute(a.name);
  for (const a of to.attributes) if (a.name !== 'style' && from.getAttribute(a.name) !== a.value) from.setAttribute(a.name, a.value);
  if (from.style.cssText !== to.style.cssText) from.style.cssText = to.style.cssText;
  const types = new Set([...Object.keys(from.__h || {}), ...Object.keys(to.__h || {})]);
  for (const t of types) setHandler(from, t, to.__h?.[t] || null);
  if (from.tagName === 'INPUT' || from.tagName === 'TEXTAREA') {
    if (document.activeElement !== from) {
      const v = to.__v ?? '';
      if (from.value !== v) from.value = v;
    }
    from.__v = to.__v;
  }
  const a = [...from.childNodes];
  const b = [...to.childNodes];
  for (let i = 0; i < b.length; i++) {
    if (i < a.length) morph(a[i], b[i]);
    else from.appendChild(b[i]);
  }
  for (let i = b.length; i < a.length; i++) a[i].remove();
}

function mount(root, ...nodes) {
  const wrap = document.createElement('div');
  wrap.append(...nodes.flat(Infinity).filter(n => n !== null && n !== undefined && n !== false));
  const a = [...root.childNodes];
  const b = [...wrap.childNodes];
  for (let i = 0; i < b.length; i++) {
    if (i < a.length) morph(a[i], b[i]);
    else root.appendChild(b[i]);
  }
  for (let i = b.length; i < a.length; i++) a[i].remove();
}

function brandMark() {
  return h('span', { class: 'mark', 'aria-hidden': 'true' },
    h('span', { class: 'a' }), h('span', { class: 'b' }),
    h('span', { class: 'c' }), h('span', { class: 'd' }),
    h('em')
  );
}

function showToast(msg, kind = '', ms = 3200) {
  clearTimeout(state.toastTimer);
  if (!msg) {
    toastEl.hidden = true;
    return;
  }
  toastEl.textContent = msg;
  toastEl.className = 'toast' + (kind ? ' ' + kind : '');
  toastEl.hidden = false;
  if (ms > 0) {
    state.toastTimer = setTimeout(() => { toastEl.hidden = true; }, ms);
  }
}

function requestId() {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
}

// ---------- Time helpers (server_time anchored, no clock skew) ----------
// Server time keeps running between snapshots. (It used to stop 1.5 s after each full
// snapshot, so the TV clock froze while nothing changed and then jumped ~5 s at once.)
function simNowMs() {
  if (!state.snap || !state.snap.server_time) return Date.now();
  const base = Date.parse(state.snap.server_time);
  const now = base + Math.max(0, Date.now() - state.lastSnapReceivedAt);
  // A new snapshot can land a few ms "earlier" (network latency): never run backwards.
  if (state.lastSimNow && now < state.lastSimNow && state.lastSimNow - now < 2000) return state.lastSimNow;
  state.lastSimNow = now;
  return now;
}

function elapsedSec(isoTs) {
  if (!isoTs) return 0;
  return Math.max(0, Math.floor((simNowMs() - Date.parse(isoTs)) / 1000));
}

function fmtMMSS(sec, padMin = true) {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return (padMin ? String(m).padStart(2, '0') : String(m)) + ':' + String(r).padStart(2, '0');
}

function fmtClockHHMM(isoTs, withSeconds = false) {
  if (!isoTs) return '';
  try {
    // The event's timezone; the device's own before the first snapshot and in `fieldops try`.
    const opts = { hour: '2-digit', minute: '2-digit', hour12: false };
    if (state.snap?.timezone && !state.user?.simulated) opts.timeZone = state.snap.timezone;
    if (withSeconds) opts.second = '2-digit';
    return new Intl.DateTimeFormat(languageLocale(), opts).format(new Date(isoTs));
  } catch {
    return isoTs.slice(11, withSeconds ? 19 : 16);
  }
}

function computeMatchPhase(cur) {
  if (!cur || !cur.match_started_at || cur.match_ended_at) return null;
  const elapsed = elapsedSec(cur.match_started_at);
  const mode = state.snap?.settings?.timer_mode || 'PHASE';
  const timing = state.snap?.settings?.match_timing || { auto_s: 30, transition_s: 8, teleop_s: 120 };
  if (mode === 'ELAPSED') {
    return { phase: t('inMatch'), timeText: fmtMMSS(elapsed, false), cue: t('elapsedTime') };
  }
  const autoS = Number(timing.auto_s ?? 30);
  const transS = Number(timing.transition_s ?? 8);
  const teleopS = Number(timing.teleop_s ?? 120);
  if (elapsed < autoS) {
    return { phase: 'AUTO', timeText: fmtMMSS(autoS - elapsed, false), cue: t('autonomousPeriod') };
  }
  if (elapsed < autoS + transS) {
    return { phase: t('transitionPhase'), timeText: fmtMMSS(autoS + transS - elapsed, false), cue: t('takeControls') };
  }
  const teleopElapsed = elapsed - (autoS + transS);
  if (teleopElapsed < teleopS) {
    const rem = teleopS - teleopElapsed;
    let cue = '';
    if (rem > 60) cue = t('flowerCountdown', { time: fmtMMSS(rem - 60, false) });
    else if (rem > 20) cue = 'FLOWER Ownership Unlocked';
    else cue = t('lastTwentySeconds');
    return { phase: 'TELEOP', timeText: fmtMMSS(rem, false), cue };
  }
  return { phase: t('endPhase'), timeText: '0:00', cue: t('matchEnded') };
}

function roleLabel(role) {
  return {
    FTA: 'FTA',
    FTAA: 'FTAA',
    FIELD_SUPERVISOR: 'Field Supervisor',
    HR: 'Head Referee',
    VIEWER: 'Monitor',
    CSA: 'CSA',
  }[role] || role;
}

// Qualification number of a label: "Q14", "Qualification 14" → 14; anything else → null.
function qualNumber(label) {
  const m = /^\s*(?:q|qual|qualification)\s*0*(\d+)\s*$/i.exec(label || '');
  return m ? Number(m[1]) : null;
}

// Nexus estimates times from its queue. If nobody advanced the queue, it lags the MATCHES
// FTC Live is already loading and its estimates inflate (seen at the Regional). Our delay uses
// the published schedule, so it stays right; the alert tells the FTA to fix the queue. Returns
// { queue, field } when Nexus queues a Qualification more than one behind, else null.
function nexusQueueBehind() {
  const nexus = state.snap?.external?.nexus;
  if (nexus?.state !== 'OK') return null;  // an old queue from a failing source proves nothing
  const queue = qualNumber(nexus.now_queuing);
  if (queue === null) return null;
  let field = null;
  for (const f of state.snap?.fields || []) {
    const n = qualNumber(f.current?.label);
    if (n !== null && (field === null || n > field)) field = n;
  }
  return field !== null && queue + 1 < field ? { queue: 'Q' + queue, field: 'Q' + field } : null;
}

function scheduleChip(sched, compact = false) {
  if (!sched || sched.state === 'UNKNOWN') return null;
  if (sched.state === 'ON_TIME') {
    return h('span', { class: 'sched ok' + (compact ? ' sm' : ''), text: t('onSchedule') });
  }
  if (sched.state === 'DELAYED') {
    const n = Math.abs(Number(sched.delta_min || 0));
    const txt = compact ? `+${n} min` : t('minutesLate', { minutes: n });
    return h('span', { class: 'sched late' + (compact ? ' sm' : ''), text: txt });
  }
  if (sched.state === 'AHEAD') {
    const n = Math.abs(Number(sched.delta_min || 0));
    const txt = compact ? `-${n} min` : t('minutesEarly', { minutes: n });
    return h('span', { class: 'sched ahead' + (compact ? ' sm' : ''), text: txt });
  }
  return null;
}

function dotClass(extState, detail) {
  if (extState === 'OK' && detail) return 'dot stale';  // working, but something it could not read
  if (extState === 'OK') return 'dot ok';
  if (extState === 'STALE') return 'dot stale';
  if (extState === 'ERROR') return 'dot err';
  return 'dot';
}

function sourceTitle(src) {
  if (!src) return '';
  return src.detail ? `${src.state} · ${st(src.detail)}` : src.state;
}

function findTemplate(kind, itemId) {
  const list = state.snap?.checklists?.[kind] || [];
  return list.find(x => x.id === itemId) || null;
}

// ---------- API layer ----------
// The server sends the fingerprint of its web UI. If it changes while this page is open,
// the server was updated: monitors reload by themselves, people get a reload button.
function noteBuild(build) {
  if (!build) return;
  if (!state.build) { state.build = build; return; }
  if (build === state.build || state.newVersion) return;
  state.newVersion = true;
  if (state.user?.role === 'VIEWER') { setTimeout(() => location.reload(), 3000); return; }
  render();
}

async function apiFetch(path, opts = {}) {
  const headers = { Authorization: 'Bearer ' + state.key };
  if (opts.body !== undefined) headers['Content-Type'] = 'application/json';
  const res = await fetch('/api/v1/' + path, {
    method: opts.method || (opts.body !== undefined ? 'POST' : 'GET'),
    headers,
    body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
    signal: AbortSignal.timeout(opts.timeout || 4000),
  });
  noteBuild(res.headers.get('x-ready-check-build'));
  if (res.status === 304) return { status: 304, data: null };
  if (opts.rawText) {
    const txt = await res.text();
    if (!res.ok) throw Object.assign(new Error(`Error (${res.status})`), { status: res.status });
    return { status: res.status, data: txt };
  }
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const err = new Error(st(data.error) || t('serverError', { status: res.status }));
    err.status = res.status;
    err.data = data;
    throw err;
  }
  return { status: res.status, data };
}

// Checklist marks set an absolute state (OK / NA / PENDING), so they can be shown before the
// server answers, queued instead of dropped, and retried with a fresh revision on 409.
const QUICK_KINDS = new Set(['check_item', 'session_check', 'field_reset']);

function applyOptimistic(kind, d) {
  const f = (state.snap?.fields || []).find(x => x.id === d.field);
  if (!f) return;
  const done = i => i.state === 'OK' || i.state === 'NA';
  if (kind === 'check_item') {
    if (f.current?.id !== d.attempt) return;
    const it = f.current.stations?.[d.station]?.items?.find(i => i.id === d.item);
    if (it) it.state = d.state;
  } else if (kind === 'field_reset') {
    const fr = f.current?.id === d.attempt ? f.current.field_reset : null;
    if (!fr) return;
    const items = fr.items || [];
    if (d.item) {
      const it = items.find(i => i.id === d.item);
      if (it) it.state = d.state;
    } else {
      items.forEach(i => { i.state = d.state; });
    }
    fr.complete = items.length > 0 && items.every(done);
  } else if (kind === 'session_check') {
    const it = f.session_check?.items?.find(i => i.id === d.item);
    if (!it) return;
    const kids = it.children || [];
    if (d.child) {
      const c = kids.find(x => x.id === d.child);
      if (c) c.state = d.state;
    } else {
      it.state = d.state;
      if (d.state === 'OK') kids.forEach(c => { c.state = 'OK'; });
    }
  }
}

async function sendQuick(kind, data) {
  const op = { kind, data };
  state.pendingOps.push(op);
  applyOptimistic(kind, data);
  render();
  const run = async () => {
    for (let attempt = 0; ; attempt++) {
      try {
        const { data: res } = await apiFetch('action', { body: {
          kind, event: state.eventId, revision: state.snap?.revision, request_id: requestId(), data,
        } });
        if (res && res.revision != null && state.snap) state.snap.revision = res.revision;
        return res;
      } catch (err) {
        if (err.status === 409 && attempt < 3) {
          await pollOnce(true); // another device changed the event: take its revision and resend
          continue;
        }
        showToast(err.message || t('saveConnectionError'), 'err', 4500);
        return null;
      }
    }
  };
  const result = state.quickQueue.then(run);
  state.quickQueue = result.catch(() => null);
  const res = await result;
  state.pendingOps = state.pendingOps.filter(x => x !== op);
  if (state.pendingOps.length === 0) await pollOnce(true);
  return res;
}

// FTA corrections that must not be re-applied over a change they did not see.
const STRICT_REVISION_KINDS = new Set(['attempt_edit', 'event_settings', 'configure']);

async function sendAction(kind, data = {}, { global = false } = {}) {
  if (QUICK_KINDS.has(kind) && !global) return sendQuick(kind, data);
  if (state.busy) return null;
  state.busy = true;
  showToast(t('saving'), '', 0);
  render();
  try {
    const payload = {
      kind,
      event: global ? null : state.eventId,
      revision: global ? null : state.snap?.revision,
      request_id: requestId(),
      data,
    };
    // Another device (or FTC Live) moved the event a moment ago: take the new revision and
    // resend, like checklist taps do. The server still validates the transition each time.
    let res;
    for (let attempt = 0; ; attempt++) {
      try {
        ({ data: res } = await apiFetch('action', { body: payload }));
        break;
      } catch (err) {
        const retryable = err.status === 409 && !(err.data && err.data.confirm)
          && !global && !STRICT_REVISION_KINDS.has(kind) && attempt < 3;
        if (!retryable) throw err;
        await pollOnce(true);
        payload.revision = state.snap?.revision;
        payload.request_id = requestId();
      }
    }
    if (kind === 'user' || kind === 'revoke') {
      const u = await apiFetch('users');
      state.users = u.data;
      if (kind === 'user' && res.user) {
        await loadQrForUser(res.user.id ?? res.user);
      }
    }
    await pollOnce(true);
    showToast(t('saved'), 'ok', 1600);
    return res;
  } catch (err) {
    if (err.status === 409 && err.data && err.data.confirm === 'OTHER_FIELD_IN_MATCH') {
      showToast('');
      const other = (state.snap?.fields || []).find(
        f => f.id !== data.field && f.current?.match_started_at && !f.current?.match_ended_at
      );
      state.confirmModal = {
        fieldId: data.field,
        attemptId: data.attempt,
        otherName: other?.name,
        otherLabel: other?.current?.label,
        startedAt: other?.current?.match_started_at,
        targetName: (state.snap?.fields || []).find(f => f.id === data.field)?.name,
      };
      render();
      return null;
    }
    if (err.status === 409) {
      await pollOnce(true);
      showToast(err.message || t('revisionConflict'), 'err', 4500);
    } else {
      showToast(err.message || t('saveError'), 'err', 4500);
    }
    return null;
  } finally {
    state.busy = false;
    render();
  }
}

async function loadQrForUser(uid) {
  const u = state.users.find(x => x.id === uid);
  if (!u) return;
  try {
    const res = await fetch('/api/v1/qr/' + encodeURIComponent(uid), {
      headers: { Authorization: 'Bearer ' + state.key },
      signal: AbortSignal.timeout(4000),
    });
    if (!res.ok) {
      const body = state.user?.web_demo ? await res.json().catch(() => ({})) : {};
      throw new Error(st(body.error) || t('qrLoadStatus', { status: res.status }));
    }
    const blob = await res.blob();
    if (state.selectedQrUser?.blobUrl) URL.revokeObjectURL(state.selectedQrUser.blobUrl);
    state.selectedQrUser = { ...u, blobUrl: URL.createObjectURL(blob) };
    render();
  } catch (err) {
    showToast(err.message || t('qrLoadError'), 'err', 3500);
  }
}

// QR is rendered via <img src="blob:..."> allowed by CSP img-src 'self' blob:

// ---------- Polling & Staleness ----------
async function pollOnce(force = false) {
  if (!state.key || !state.eventId) return;
  // Slow Wi-Fi: never stack background polls; forced ones (after an action) always go.
  if (!force && state.pollInFlight) return;
  state.pollInFlight = true;
  const started = Date.now();
  let status = 0;
  try { status = await pollOnceInner(force); } finally { state.pollInFlight = false; }
  // Long poll: ask again right away after a change, or after the server held an unchanged
  // answer (≥ 1 s), so the next change arrives the moment it happens. A server that answers
  // 304 at once (no long poll) or an error falls back to the 300 ms interval: never a tight loop.
  const held = status === 304 && Date.now() - started >= 1000;
  if (!force && (status === 200 || held) && !state.busy && document.visibilityState !== 'hidden') {
    setTimeout(() => pollOnce(false), 0);
  }
}

async function pollOnceInner(force) {
  const qs = !force && state.snap
    ? `?since=${state.snap.revision}:${state.snap.external_revision}&wait=3`
    : '';
  try {
    const res = await apiFetch(`event/${encodeURIComponent(state.eventId)}${qs}`, { timeout: qs ? 7000 : 4000 });
    state.lastGoodPollAt = Date.now();
    state.stale = false;
    if (res.status === 200 && res.data) {
      state.snap = res.data;
      soundCheck();
      pollCycle();
      // Keep marks that are still on their way to the server visible.
      for (const op of state.pendingOps) applyOptimistic(op.kind, op.data);
      state.lastSnapReceivedAt = Date.now();
      render();
    }
    return res.status;
  } catch (err) {
    if (err.status === 401) {
      logout(t('accessRevoked'));
      return 0;
    }
    checkStale();
    return 0;
  }
}

// The pace of the cycle depends on the clock, so it has its own short poll. Only the FTA's
// main screen asks for it: the server answers 403 to every other role.
const CYCLE_POLL_MS = 2000;
const CYCLE_TTL_MS = 10000;

function wantsCycle() {
  return state.user?.role === 'FTA' && location.pathname === '/' && !!state.eventId;
}

async function pollCycle() {
  if (!wantsCycle() || state.cycleInFlight || document.visibilityState === 'hidden') return;
  state.cycleInFlight = true;
  try {
    const { data } = await apiFetch(`cycle/${encodeURIComponent(state.eventId)}`, { timeout: 4000 });
    state.cycle = { ...data, at: Date.now() };
    cycleSoundCheck();
  } catch {
    // Old numbers are worse than none: they would go on counting.
    if (state.cycle && Date.now() - state.cycle.at > CYCLE_TTL_MS) state.cycle = null;
  } finally {
    state.cycleInFlight = false;
  }
  const typing = ['INPUT', 'TEXTAREA'].includes(document.activeElement?.tagName);
  if (state.snap && !typing && !state.busy) render();
}

function checkStale() {
  if (!state.lastGoodPollAt) return;
  const age = Date.now() - state.lastGoodPollAt;
  const isNowStale = age > 5000;
  if (isNowStale !== state.stale || isNowStale) {
    state.stale = isNowStale;
    render();
  }
}

// Browsers freeze timers on a locked phone or a hidden tab (measured: one poll per minute).
// When the page is seen again, refresh right away instead of showing old data.
function refreshNow() {
  if (document.visibilityState === 'hidden' || !state.key || !state.eventId) return;
  pollOnce(true).then(() => checkStale());
}
document.addEventListener('visibilitychange', refreshNow);
window.addEventListener('pageshow', refreshNow);
window.addEventListener('focus', refreshNow);
window.addEventListener('online', refreshNow);

function startLoops() {
  clearInterval(state.pollTimer);
  clearInterval(state.tickTimer);
  clearInterval(state.cycleTimer);
  state.cycleTimer = setInterval(pollCycle, CYCLE_POLL_MS);
  pollCycle();
  state.pollTimer = setInterval(() => {
    if (!state.busy) pollOnce(false);
  }, 300);
  state.tickTimer = setInterval(() => {
    // Repaint once per displayed second, right after it changes (no skipped seconds).
    const second = Math.floor(simNowMs() / 1000);
    if (second === state.lastTickSecond) return;
    state.lastTickSecond = second;
    checkStale();
    // Re-render timers cleanly when not typing in an input/textarea
    const active = document.activeElement;
    const typing = active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA');
    if (state.snap && !typing && !state.busy) {
      render();
    }
  }, 200);
}

// ---------- Auth & Routing ----------
function routeForRole(role, currentPath) {
  if (currentPath.startsWith('/monitor/')) return currentPath;
  if (role === 'FTA') return '/';
  if (role === 'FTAA') return '/t';
  if (role === 'FIELD_SUPERVISOR') return '/fs';
  if (role === 'HR' || role === 'VIEWER') return '/monitor';
  return '/';
}

async function authenticate(rawKey, fromHash = false) {
  const k = (rawKey || '').trim();
  if (!k) return;
  state.key = k;
  try {
    const { data: sess } = await apiFetch('session');
    state.user = sess;
    writeStorage('fta.key', k);
    const { data: evs } = await apiFetch('events');
    state.eventId = evs.events?.[0]?.id || null;
    if (sess.role === 'FTA') {
      const { data: u } = await apiFetch('users');
      state.users = u;
      if (u.length && !sess.web_demo) await loadQrForUser(u[0].id);
    }
    const target = routeForRole(sess.role, location.pathname);
    if (location.pathname !== target) {
      history.replaceState(null, '', target);
    }
    if (state.eventId) {
      await pollOnce(true);
    }
    startLoops();
    render();
  } catch (err) {
    state.key = '';
    state.user = null;
    writeStorage('fta.key', null);
    if (fromHash) showToast(t('invalidQrKey'), 'err', 4500);
    else showToast(err.message || t('invalidKey'), 'err', 4500);
    render();
  }
}

function logout(msg = '') {
  clearInterval(state.pollTimer);
  clearInterval(state.tickTimer);
  clearInterval(state.cycleTimer);
  state.cycle = state.cycleSounded = null;
  state.key = '';
  state.user = null;
  state.snap = null;
  state.users = [];
  state.stale = false;
  writeStorage('fta.key', null);
  history.replaceState(null, '', '/');
  if (msg) showToast(msg, 'err', 4000);
  render();
}

// ---------- VIEW 1: LOGIN ----------
function languageToggle() {
  // The page of the web demo has one for the three screens.
  if (state.user?.web_demo) return null;
  const choose = lang => {
    if (lang === currentLanguage()) return;
    setLanguage(lang);
    render();
  };
  return h('div', { class: 'language-toggle', role: 'group', 'aria-label': t('language') },
    h('button', { type: 'button', lang: 'es', text: 'ES', 'aria-pressed': String(currentLanguage() === 'es'), onClick: () => choose('es') }),
    h('span', { 'aria-hidden': 'true', text: '|' }),
    h('button', { type: 'button', lang: 'en', text: 'EN', 'aria-pressed': String(currentLanguage() === 'en'), onClick: () => choose('en') })
  );
}

function renderLogin() {
  let keyVal = state.loginKey || '';
  const form = h('form', {
    class: 'login-bottom',
    onSubmit: e => {
      e.preventDefault();
      authenticate(keyVal, false);
    },
  },
    h('p', { class: 'login-hint', text: t('qrLoginHint') }),
    h('input', {
      class: 'input',
      type: 'password',
      placeholder: t('pasteKey'),
      'aria-label': t('accessKey'),
      autocomplete: 'off',
      value: state.loginKey || '',
      onInput: e => { keyVal = e.target.value; state.loginKey = keyVal; },
    }),
    h('button', { class: 'primary login-btn', type: 'submit', text: t('signIn') })
  );

  return h('div', { class: 'login' },
    h('div', { class: 'login-top' }, brandMark(), languageToggle()),
    h('h1', null, 'FTC', h('br'), 'FieldOps'),
    h('p', { text: t('loginInstructions') }),
    state.loginNotice
      ? h('div', { class: 'ok-card' },
          h('div', { class: 'n', text: t('signedInAs', { name: state.loginNotice.name }) }),
          h('div', { class: 'r', text: state.loginNotice.roleLabel })
        )
      : null,
    form
  );
}

// ---------- VIEW 2: MONITOR (mockups 1-5) ----------
function resolveMonitorField() {
  const fields = state.snap?.fields || [];
  const m = location.pathname.match(/^\/monitor\/([^/]+)$/);
  if (m) {
    const id = decodeURIComponent(m[1]);
    return fields.find(f => f.id === id) || null;
  }
  if (fields.length === 1) return fields[0];
  // A TV opened from its QR lands on /monitor: take the FIELD named in the person ("TV FIELD 2").
  const who = (state.user?.name || '').toUpperCase();
  const named = fields
    .filter(f => new RegExp(`(^|\\W)${f.name.toUpperCase().replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}($|\\W)`).test(who))
    .sort((a, b) => b.name.length - a.name.length);
  return named[0] || null;
}

function renderMonitorPicker() {
  const fields = state.snap?.fields || [];
  if (!fields.length) return h('div', { class: 'pad' }, languageToggle(), t('noConfiguredField'));
  return h('div', { class: 'pad-col' },
    languageToggle(),
    h('div', { class: 'h2', text: t('chooseMonitorField') }),
    ...fields.map(f => h('button', {
      class: 'primary', type: 'button', text: f.name,
      onClick: () => { history.replaceState(null, '', '/monitor/' + encodeURIComponent(f.id)); render(); },
    }))
  );
}

function renderMonitor() {
  const f = resolveMonitorField();
  if (!f) return renderMonitorPicker();
  const cur = f.current;
  const isStale = state.stale;
  const isHr = f.owner === 'HEAD_REFEREE';
  const phase = computeMatchPhase(cur);
  const ftc = state.snap?.external?.ftclive;

  // Header
  const sched = !isStale ? scheduleChip(f.schedule, false) : null;
  const showPrepClock = !isHr && cur && cur.created_at;
  const topEl = h('header', { class: 'mon-top' },
    h('div', { class: 'match mono', text: cur?.label || '—' }),
    h('div', { class: 'meta' },
      h('div', { class: 'field-row' },
        h('span', { class: 'field', text: f.name }),
        state.snap?.mode === 'DEMO' ? h('span', { class: 'demo', text: 'DEMO' }) : null
      ),
      h('span', { class: 'src' },
        h('i', { class: dotClass(ftc?.state) }),
        !cur ? t('noMatch') : cur.source === 'MANUAL' ? 'Manual' : cur.source === 'PLANNED' ? t('awaitingBracket') : 'FTC Live'
      )
    ),
    sched,
    showPrepClock
      ? h('div', { class: 'clock' },
          h('div', { class: 't mono', text: fmtMMSS(elapsedSec(cur.created_at), true) }),
          h('div', { class: 'l', text: t('preparing') })
        )
      : null,
    languageToggle()
  );

  // Alliances
  const stations = cur?.stations || [];
  function renderAlliance(color, title, pair) {
    const missing = pair.filter(s => s.status !== 'READY' && s.status !== 'NO_PARTICIPA').length;
    const aokText = missing === 0 ? t('allianceReady') : (missing === 1 ? t('oneMissing') : t('missingStationsCount', { count: missing }));

    const cards = pair.map(s => {
      let cls = 'st';
      let stateText = t('stationMissingUpper');
      let subText = '';
      if (s.status === 'READY') {
        cls += ' ready';
        stateText = t('stationReadyUpper');
      } else if (s.status === 'NOT_ARRIVED') {
        cls += ' late';
        stateText = t('robotAbsentUpper');
        subText = !isStale && s.not_arrived_since ? t('elapsedAgo', { time: fmtMMSS(elapsedSec(s.not_arrived_since), false) }) : '';
      } else if (s.status === 'ISSUE') {
        cls += ' issue';
        stateText = !isStale && s.issue_since ? `ISSUE ${fmtMMSS(elapsedSec(s.issue_since), true)}` : 'ISSUE';
        if (!isStale && s.issue) {
          const cat = categoryLabel(s.issue.category);
          subText = `${cat} · ${s.issue.text}`;
        }
      } else if (s.status === 'WAITING') {
        cls += ' pending';
        stateText = t('stationLoadingUpper');
        subText = t('waitingFtcLiveLower');
      } else if (s.status === 'NO_PARTICIPA') {
        cls += ' bypass';
        stateText = t('stationBypassedUpper');
        subText = s.bypass ? t('bypassedByFta') : t('noTeamLower');
      } else {
        cls += ' pending';
        stateText = t('stationMissingUpper');
        subText = !isStale ? (st(s.first_pending) || '') : '';
      }

      const chips = [];
      if (!isStale) {
        if ((s.alerts || []).includes('FIRST_TIME')) chips.push(h('span', { class: 'chip', text: t('firstTime') }));
        if ((s.alerts || []).includes('NOTE')) chips.push(h('span', { class: 'chip', text: t('noteBadge') }));
        if ((s.alerts || []).includes('UNINSPECTED')) chips.push(h('span', { class: 'chip', text: t('uninspected') }));
      }

      return h('div', { class: cls },
        h('span', { class: 'pos', text: s.station }),
        h('span', { class: 'team mono', text: s.status === 'NO_PARTICIPA' ? '—' : (s.team || '—') }),
        h('span', { class: 'state', text: stateText }),
        h('span', { class: 'sub', text: subText }),
        h('span', { class: 'chips' }, chips)
      );
    });

    return h('div', { class: `alliance ${color}` },
      h('div', { class: 'ahead' },
        title,
        h('span', { class: 'aok ' + (missing === 0 ? 'ok' : 'pend'), text: aokText })
      ),
      cards
    );
  }

  const alliancesEl = h('div', { class: 'alliances' },
    renderAlliance('red', t('redAlliance'), stations.slice(0, 2)),
    renderAlliance('blue', t('blueAlliance'), stations.slice(2, 4))
  );

  // Reset bar
  let resetBar;
  if (isStale) {
    resetBar = h('div', { class: 'resetbar', text: t('unknownFieldData') });
  } else if (isHr) {
    const since = cur?.handoff_at ? t('sinceTime', { time: fmtClockHHMM(cur.handoff_at) }) : '';
    resetBar = h('div', { class: 'resetbar yes', text: t('hrOwnsSince', { since }) });
  } else if (cur?.field_reset) {
    const fr = cur.field_reset;
    const steps = h('span', { class: 'steps' },
      (fr.items || []).map((it, idx) =>
        h('i', { class: it.state === 'OK' || it.state === 'NA' ? 'ok' : '', text: RESET_LETTERS[idx] || String(idx + 1) })
      )
    );
    if (fr.complete) {
      const who = fr.done_by || 'Field Supervisor';
      const at = fr.at ? ' ' + fmtClockHHMM(fr.at) : '';
      resetBar = h('div', { class: 'resetbar yes' }, t('fieldResetBy', { name: who, time: at }), steps);
    } else {
      const firstPend = (fr.items || []).find(it => it.state === 'PENDING');
      const hint = firstPend ? t('pendingResetItem', { item: st(firstPend.label) }) : '';
      resetBar = h('div', { class: 'resetbar no' }, t('fieldNotReset', { hint }), steps);
    }
  } else {
    resetBar = h('div', { class: 'resetbar', text: t('noLoadedMatch') });
  }

  // Banner
  let bannerEl;
  if (isStale) {
    const age = Math.max(1, Math.floor((Date.now() - state.lastGoodPollAt) / 1000));
    bannerEl = h('div', { class: 'banner stale', text: t('offlineAge', { seconds: age }) });
  } else if (phase) {
    bannerEl = h('div', { class: 'banner match' },
      h('span', { class: 'ph', text: phase.phase }),
      h('span', { class: 'cue', text: phase.cue }),
      h('span', { class: 'tm', text: phase.timeText })
    );
  } else if (f.banner === 'LISTO_PARA_HANDOFF') {
    bannerEl = h('div', { class: 'banner ready', text: t('handoffReadyUpper') });
  } else if (f.banner === 'RETURN_REQ') {
    bannerEl = h('div', { class: 'banner ret', text: t('returnRequestedUpper') });
  } else if (f.banner === 'HR_OWNS') {
    bannerEl = h('div', { class: 'banner hr', text: t('hrOwnsUpper') });
  } else if (f.banner === 'FTA_OWNS') {
    const missingSt = stations.filter(s => s.status !== 'READY' && s.status !== 'NO_PARTICIPA').length;
    const resetMissing = cur?.field_reset && !cur.field_reset.complete;
    let detail = '';
    if (missingSt > 0 && resetMissing) detail = t('missingStationsAndReset', { count: missingSt, station: missingSt === 1 ? t('stationSingular') : t('stationPlural') });
    else if (missingSt > 0) detail = t('missingStationsOnly', { count: missingSt, station: missingSt === 1 ? t('stationSingular') : t('stationPlural') });
    else if (resetMissing) detail = t('resetMissing');
    bannerEl = h('div', { class: 'banner fta' }, t('ftaOwnsUpper'), detail ? h('small', { text: detail }) : null);
  } else {
    bannerEl = h('div', { class: 'banner fta', text: t('ownerUnknownUpper') });
  }

  const monClass = 'mon v3' + (isStale ? ' is-stale' : '') + (isHr ? ' is-hr' : '');
  return h('div', { class: monClass }, topEl, alliancesEl, resetBar, bannerEl);
}

// ---------- VIEW 3: TABLET FTAA (/t, mockups 6-9) ----------
// Override: the FTA side takes the FIELD back without waiting for the HR (handoff by mistake,
// a robot to re-check). Asks first; the timeline records it as OVERRIDE.
function takeBackButton(f, cls = '') {
  return h('button', {
    class: cls, type: 'button', text: t('recoverField'),
    onClick: () => {
      if (!window.confirm(t('recoverFieldConfirm', { field: f.name }))) return;
      sendAction('ownership', { field: f.id, action: 'TAKE_BACK', attempt: f.current?.id });
    },
  });
}

// Past ISSUEs of this team (any FIELD), not the ones of the MATCH on screen.
function pastIssues(s, cur) {
  return (s?.history || []).filter(x => x.attempt !== cur?.id);
}

// FIELDs this tablet works on. An FTAA only gets the FIELDs the FTA assigned to it (the server
// rejects handoff, Field Reset, flags and photos anywhere else); the FTA gets every FIELD.
function ftaaFields() {
  const fields = state.snap?.fields || [];
  if (state.user?.role === 'FTA') return fields;
  return fields.filter(f => f.delegate && f.delegate.id === state.user?.actor);
}

// FIELDs a new FTAA gets: the FTA's pick, else the FIELDs nobody has. Never takes a FIELD from
// another FTAA unless the FTA taps it (each FIELD has one FTAA).
function newFtaaFields() {
  const fields = state.snap?.fields || [];
  if (state.newUserFields) return state.newUserFields.filter(id => fields.some(f => f.id === id));
  return fields.filter(f => !f.delegate).map(f => f.id);
}

// FIELD button label; names the FTAA a tap would replace (tablets have no hover).
function fieldAssignLabel(f, userId) {
  return f.delegate && f.delegate.id !== userId ? `${f.name} · ${t('replaces', { name: f.delegate.name })}` : f.name;
}

// FIELDs delegated to this person (People & QR).
function delegatedFields(userId) {
  return (state.snap?.fields || []).filter(f => f.delegate && f.delegate.id === userId);
}

function resolveFtaaField() {
  const mine = ftaaFields();
  let saved = null;
  try { saved = localStorage.getItem('fta.ftaaField'); } catch { saved = null; }
  return mine.find(f => f.id === saved) || mine[0];
}

function ftaaFieldPicker(current) {
  const mine = ftaaFields();
  if (mine.length < 2) return null;
  return h('div', { class: 'seg field-pick' }, mine.map(f => h('button', {
    class: f.id === current?.id ? 'on' : '', type: 'button', text: f.name,
    onClick: () => {
      try { localStorage.setItem('fta.ftaaField', f.id); } catch { /* per-device convenience only */ }
      state.tabletStation = null;
      state.tabletSessionMode = false;
      render();
    },
  })));
}

// "P1", "Practice 2": the only MATCHES where the FTAA may swap a team (practice fill-ins).
function isPracticeLabel(label) {
  const l = String(label || '').trim().toLowerCase();
  return /^(p|practice)\s*0*\d+$/.test(l);
}

function renderTablet() {
  const f = resolveFtaaField();
  if (!f) {
    return h('div', { class: 'pad' }, languageToggle(),
      h('div', { class: 'h2', text: t('noAssignedField') }),
      h('p', { class: 'lead', text: t('noAssignedFieldHelp') }));
  }
  const mustShowSession = f.session_check && !f.session_check.complete && !state.tabletSessionDismissed;
  if (state.tabletSessionMode || mustShowSession) return renderLongChecklistView(f, true);
  if (state.tabletStation) {
    const sf = (state.snap?.fields || []).find(x => x.id === state.tabletStation.fieldId) || f;
    return renderStationScreen(sf, state.tabletStation.stationIdx, () => {
      state.tabletStation = null;
      render();
    });
  }

  const cur = f.current;
  const stations = cur?.stations || [];
  const ftc = state.snap?.external?.ftclive;
  const nex = state.snap?.external?.nexus;

  const appBar = h('div', { class: 'app-bar' },
    h('span', { class: 'title', text: f.name }),
    h('span', { class: 'match mono', text: cur?.label || '—' }),
    ftaaFieldPicker(f),
    scheduleChip(f.schedule, true),
    h('span', { class: 'who' },
      h('i', { class: dotClass(ftc?.state) }),
      `${state.user?.name || 'FTAA'} · ${roleLabel(state.user?.role)}`
    ),
    installButton(),
    languageToggle()
  );

  function renderAllianceBlock(color, title, pair, offset) {
    const missing = pair.filter(s => s.status !== 'READY' && s.status !== 'NO_PARTICIPA').length;
    const aokText = missing === 0 ? t('allianceReady') : (missing === 1 ? t('oneMissing') : t('missingStationsCount', { count: missing }));
    return [
      h('div', { class: `aband ${color}` },
        title,
        h('span', { class: 'aok ' + (missing === 0 ? 'ok' : 'pend'), text: aokText })
      ),
      h('div', { class: 'grid4' }, pair.map((s, idx) => {
        const stIdx = offset + idx;
        let cls = 'tile';
        let stateNode = t('stationMissing');
        let subText = '';
        if (s.status === 'READY') {
          cls += ' ready';
          stateNode = t('stationReady');
        } else if (s.status === 'NOT_ARRIVED') {
          cls += ' issue';
          const tm = s.not_arrived_since ? fmtMMSS(elapsedSec(s.not_arrived_since), false) : '0:00';
          stateNode = [t('robotAbsentWithTime'), h('span', { class: 'mono', text: tm })];
          subText = t('notifyQueuing');
        } else if (s.status === 'ISSUE') {
          cls += ' issue';
          const tm = s.issue_since ? fmtMMSS(elapsedSec(s.issue_since), true) : '00:00';
          stateNode = ['ISSUE ', h('span', { class: 'mono', text: tm })];
          const cat = s.issue ? (categoryLabel(s.issue.category)) : '';
          subText = s.issue ? `${cat} · ${s.issue.text}` : '';
        } else if (s.status === 'WAITING') {
          cls += ' pending';
          stateNode = t('stationLoading');
          subText = t('waitingFtcLive');
        } else if (s.status === 'NO_PARTICIPA') {
          cls += ' bypass';
          stateNode = t('stationBypassed');
        } else {
          cls += ' pending';
          const total = s.items.length;
          const rem = s.items.filter(i => i.state === 'PENDING').length;
          stateNode = t('pendingChecks', { remaining: rem, total });
          subText = st(s.first_pending) || '';
        }

        const chips = [];
        if ((s.alerts || []).includes('FIRST_TIME')) chips.push(h('span', { class: 'chip', text: t('firstTime') }));
        if ((s.alerts || []).includes('NOTE')) chips.push(h('span', { class: 'chip', text: t('noteBadge') }));
        { const past = pastIssues(s, f.current).length;
          if (past) chips.push(h('span', { class: 'chip warn', text: t('priorIssuesBadge', { count: past, suffix: past > 1 ? 's' : '' }) })); }
        if (s.swapped_from) chips.push(h('span', { class: 'chip', text: t('previousTeam', { team: s.swapped_from }) }));
        if ((s.alerts || []).includes('TRIAGE_LONG')) chips.push(h('span', { class: 'chip', text: '⏱ triage > 2 min' }));
        if ((s.alerts || []).includes('UNINSPECTED')) chips.push(h('span', { class: 'chip', text: t('uninspected') }));

        return h('button', {
          class: cls,
          type: 'button',
          onClick: () => {
            state.tabletStation = { fieldId: f.id, stationIdx: stIdx };
            render();
          },
        },
          h('span', { class: `pos ${color}`, text: s.station }),
          h('span', { class: 'team mono', text: s.status === 'NO_PARTICIPA' ? '—' : (s.team || '—') }),
          h('span', { class: 'state' }, stateNode),
          h('span', { class: 'sub', text: subText }),
          chips.length ? h('span', { class: 'chips' }, chips) : null
        );
      })),
    ];
  }

  const fr = cur?.field_reset;
  const resetDone = fr ? fr.items.filter(i => i.state === 'OK' || i.state === 'NA').length : 0;
  const resetTotal = fr ? fr.items.length : 5;
  const ownLabel = f.banner === 'LISTO_PARA_HANDOFF' ? t('handoffReady')
    : f.owner === 'HEAD_REFEREE' ? t('hrOwns')
    : (f.owner === 'UNKNOWN' || f.banner === 'UNKNOWN') ? t('ownerUnknown')
    : t('ftaOwns');

  return h('div', { class: 'screen-full' },
    state.stale ? renderOfflineBar() : null,
    appBar,
    h('div', { class: 'pad-bottom' },
      renderTeamsIn(f),
      renderAllianceBlock('red', t('redAlliance'), stations.slice(0, 2), 0),
      renderAllianceBlock('blue', t('blueAlliance'), stations.slice(2, 4), 2),
      h('div', { class: 'h2 h2-mt-lg', text: t('resetStepsTitle') }),
      h('p', { class: 'lead lead-sm', text: t('resetInstructions') }),
      renderResetCard(f, { collapsed: true }),
      openFieldProblems(f).map(is => h('div', { class: 'note fp-note' },
        h('div', { text: t('fieldProblemSummary', { problem: fieldProblemText(is) }) }),
        h('div', { class: 'prio-tag ' + (is.priority || 'none').toLowerCase(), text: priorityLabel(is.priority) }),
        photoThumbs(is),
        photoButton(files => attachPhotos(f.id, is.id, files)))),
      fieldProblemButton(f, 'danger fp-wide')
    ),
    h('div', { class: 'footer-bar' },
      h('span', { class: 'own' + (f.banner === 'LISTO_PARA_HANDOFF' ? ' ready' : ''), text: ownLabel }),
      h('span', { class: 'fmeta', text: t('fieldResetProgress', { done: resetDone, total: resetTotal }) }),
      nex?.now_queuing ? h('span', { class: 'fqueue' }, t('queuingSource'), h('span', { class: 'mono', text: nex.now_queuing })) : null,
      h('span', { class: 'fright' },
        h('button', {
          class: 'linkbtn',
          type: 'button',
          text: t('longChecklist'),
          onClick: () => { state.tabletSessionMode = true; render(); },
        }),
        f.owner === 'HEAD_REFEREE' ? takeBackButton(f, 'linkbtn') : null,
        // Same transition as the FTA's «Handoff hecho»; never blocks (409 only asks to confirm).
        // hr_previous_match: the HR kept the FIELD from a finished MATCH; hand off this one directly.
        cur && (f.owner !== 'HEAD_REFEREE' || f.hr_previous_match)
          ? h('button', {
              class: (f.banner === 'LISTO_PARA_HANDOFF' ? 'primary compact-flush' : 'linkbtn') + ' handoff-btn',
              type: 'button',
              text: t('handoffToHr'),
              onClick: () => sendAction('ownership', { field: f.id, action: 'HANDOFF', attempt: cur.id }),
            })
          : null
      )
    )
  );
}

// «Equipos en cancha»: one tap when the teams of the loaded MATCH walk in. It can be undone.
function renderTeamsIn(f) {
  const cur = f.current;
  if (!cur || cur.source === 'PLANNED' || cur.match_started_at) return null;
  const mark = on => sendAction('teams_in', { field: f.id, attempt: cur.id, on });
  return h('div', { class: 'teams-in' }, cur.teams_in_at
    ? [h('span', { text: '✓ ' + t('teamsInSince', { time: fmtClockHHMM(cur.teams_in_at) }) }),
       h('button', { class: 'linkbtn', type: 'button', text: t('undo'), onClick: () => mark(false) })]
    : h('button', { class: 'primary', type: 'button', text: t('teamsIn'), onClick: () => mark(true) }));
}

// ---------- Robot to robot: arrows, dots and swipe, in a circle ----------
const STATION_DOT = { READY: 'ok', ISSUE: 'bad', NOT_ARRIVED: 'bad', NO_PARTICIPA: 'off' };

// Moves the open station screen by `delta` robots, wrapping BLUE 2 -> RED 1.
function goStation(delta) {
  const ts = state.tabletStation;
  if (!ts) return;
  const field = (state.snap?.fields || []).find(x => x.id === ts.fieldId);
  const n = field?.current?.stations?.length || 4;
  ts.stationIdx = (((ts.stationIdx + delta) % n) + n) % n;
  window.scrollTo(0, 0);
  render();
}

function renderStationNav(stations, current) {
  return h('div', { class: 'station-nav' },
    h('button', { class: 'ghost nav-arrow', type: 'button', text: '‹', 'aria-label': t('prevRobot'), onClick: () => goStation(-1) }),
    h('div', { class: 'nav-dots' }, stations.map((st, i) => h('button', {
      class: `nav-dot ${i < 2 ? 'red' : 'blue'} ${STATION_DOT[st.status] || 'pending'}${i === current ? ' on' : ''}`,
      type: 'button', 'aria-label': `${st.station} ${st.team || ''}`.trim(),
      onClick: () => goStation(i - current),
    }, h('span', { text: st.station }), h('b', { class: 'mono', text: st.status === 'NO_PARTICIPA' ? '—' : (st.team || '—') })))),
    h('button', { class: 'ghost nav-arrow', type: 'button', text: '›', 'aria-label': t('nextRobot'), onClick: () => goStation(1) })
  );
}

// A gesture only counts on the station screen, outside text fields and open sheets/modals,
// and when it is clearly horizontal (so scrolling the checklist never changes robot).
function stationGestureAllowed(target) {
  if (!state.tabletStation || !document.querySelector('.station-screen')) return false;
  if (document.querySelector('.modal-backdrop, .sheet, .dim')) return false;
  return !(target instanceof Element && target.closest('input, textarea, select, [contenteditable]'));
}

let swipeStart = null;
document.addEventListener('touchstart', e => {
  const t = e.touches[0];
  swipeStart = e.touches.length === 1 && stationGestureAllowed(e.target)
    ? { x: t.clientX, y: t.clientY, at: Date.now() } : null;
}, { passive: true });
document.addEventListener('touchend', e => {
  const start = swipeStart;
  swipeStart = null;
  const t = e.changedTouches[0];
  if (!start || !t || Date.now() - start.at > 800) return;
  const dx = t.clientX - start.x;
  const dy = t.clientY - start.y;
  if (Math.abs(dx) < 60 || Math.abs(dx) < 1.5 * Math.abs(dy)) return;
  goStation(dx < 0 ? 1 : -1);
}, { passive: true });
document.addEventListener('keydown', e => {
  if ((e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') || !stationGestureAllowed(e.target)) return;
  e.preventDefault();
  goStation(e.key === 'ArrowRight' ? 1 : -1);
});

function renderStationScreen(f, stationIdx, onBack) {
  const cur = f.current;
  const s = cur?.stations?.[stationIdx];
  if (!s) return h('div', { class: 'pad', text: t('stationUnavailable') });
  const color = stationIdx < 2 ? 'red' : 'blue';
  const doneCount = s.items.filter(i => i.state === 'OK' || i.state === 'NA').length;
  const totalCount = s.items.length;
  const pct = totalCount ? Math.round((doneCount / totalCount) * 100) : 0;

  const progressFill = h('i', { class: doneCount === totalCount ? 'done' : '' });
  progressFill.style.width = pct + '%';

  const appBar = h('div', { class: 'app-bar' },
    h('button', { class: 'ghost', type: 'button', text: t('backToStations'), onClick: onBack }),
    h('span', { class: 'title' },
      h('span', { class: `pchip ${color}`, text: s.station }),
      ' ',
      h('span', { class: 'mono', text: s.team || '—' })
    ),
    h('span', { class: 'match-right mono', text: cur?.label || '—' }),
    languageToggle()
  );
  const canSwap = isPracticeLabel(cur?.label) && (state.user?.role === 'FTAA' || state.user?.role === 'FTA');
  const swapBtn = canSwap
    ? h('button', {
        class: 'ghost swap-btn', type: 'button', text: t('practiceSwap', { team: s.team || '—' }),
        onClick: () => {
          state.teamSwapModal = { fieldId: f.id, attemptId: cur.id, stationIdx, station: s.station,
            team: '', teams: (cur.stations || []).map(x => x.team || null) };
          render();
        },
      })
    : null;

  const past = pastIssues(s, cur);
  const historyEl = past.length
    ? h('div', { class: 'note history' },
        h('b', { text: t('stationIssueHistory', { team: s.team, count: past.length, suffix: past.length > 1 ? 's' : '' }) }),
        past.slice(-3).reverse().map(x => h('div', { class: 'hist-row' },
          h('span', { class: 'mono', text: `${x.label || '—'} · ${x.field}` }),
          ' ',
          h('span', { text: `${categoryLabel(x.category)}: ${x.text}${x.closed ? '' : t('openSuffix')}` }),
          photoThumbs({ photos: (x.photos || []).map(id => ({ id, by: x.field })) })
        )))
    : null;
  const openIssue = (f.issues || []).find(x => !x.closed && x.attempt === cur?.id && x.station === stationIdx);
  const issueEl = openIssue
    ? h('div', { class: 'note issue-note' },
        h('b', { text: t('openIssueCategory', { category: categoryLabel(openIssue.category) }) }),
        h('div', { text: openIssue.observations?.[0]?.text || '' }),
        photoThumbs(openIssue),
        photoButton(files => attachPhotos(f.id, openIssue.id, files), t('addPhotoIcon')))
    : null;
  const swapEl = s.swapped_from
    ? h('div', { class: 'note', text: t('practiceSwapNotice', { team: s.swapped_from }) })
    : null;

  const notesEls = (s.notes || []).map(n =>
    h('div', { class: 'note' },
      h('b', { text: t('priorNote') }),
      h('br'),
      n.text
    )
  );

  const flagButtons = h('div', { class: 'flag-row' },
    h('button', {
      class: 'ghost' + (s.not_arrived ? ' on' : ''),
      type: 'button',
      text: s.not_arrived ? t('markRobotArrived') : t('markRobotAbsent'),
      onClick: () => sendAction('station_flag', {
        field: f.id, attempt: cur.id, station: stationIdx,
        flag: s.not_arrived ? 'ARRIVED' : 'NOT_ARRIVED',
      }),
    }),
    state.user?.role === 'FTA'
      ? h('button', {
          class: 'ghost' + (s.bypass ? ' on' : ''),
          type: 'button',
          text: s.bypass ? t('reactivateStation') : t('stationBypassed'),
          onClick: () => sendAction('station_bypass', { field: f.id, attempt: cur.id, station: stationIdx, on: !s.bypass }),
        })
      : null
  );

  const rows = s.items.map(it => {
    const tpl = findTemplate('short', it.id);
    const cls = 'row' + (it.state === 'OK' ? ' ok' : it.state === 'NA' ? ' na' : '');
    const byLine = it.by && it.at
      ? `${it.by} · ${fmtClockHHMM(it.at, true)}`
      : (it.id === 'ds' && it.state === 'PENDING' ? t('dsCriteria') : null);

    return h('div', { class: cls },
      h('div', null,
        h('div', { class: 'lbl', text: st(it.label) }),
        byLine ? h('div', { class: 'by', text: byLine }) : null,
        h('button', {
          class: 'more',
          type: 'button',
          text: t('moreDetails'),
          onClick: () => {
            state.detailSheet = {
              kind: 'short', fieldId: f.id, attemptId: cur.id, stationIdx,
              itemId: it.id, label: it.label,
              detail: tpl?.detail, detailKey: 'stationDetailFallback',
              ref: tpl?.ref || null, state: it.state,
            };
            render();
          },
        })
      ),
      h('button', {
        class: 'b-ok', type: 'button', text: 'OK',
        onClick: () => sendAction('check_item', {
          field: f.id, attempt: cur.id, station: stationIdx, item: it.id,
          state: it.state === 'OK' ? 'PENDING' : 'OK',
        }),
      }),
      h('button', {
        class: 'b-na', type: 'button', text: 'N/A',
        onClick: () => sendAction('check_item', {
          field: f.id, attempt: cur.id, station: stationIdx, item: it.id,
          state: it.state === 'NA' ? 'PENDING' : 'NA',
        }),
      })
    );
  });

  return h('div', { class: 'screen-full station-screen' },
    state.stale ? renderOfflineBar() : null,
    appBar,
    renderStationNav(cur.stations || [], stationIdx),
    h('div', { class: 'pad' },
      issueEl,
      historyEl,
      swapEl,
      notesEls,
      swapBtn,
      flagButtons,
      h('div', { class: 'progress' },
        h('span', { class: 'mono', text: `${doneCount} / ${totalCount}` }),
        h('div', { class: 'bar' }, progressFill)
      ),
      h('div', { class: 'checklist' }, rows),
      h('div', { class: 'bottom-actions' },
        h('button', {
          class: 'danger', type: 'button', text: t('reportIssue'),
          onClick: () => {
            state.issueSheet = {
              fieldId: f.id, attemptId: cur.id, stationIdx, team: s.team,
              stationLabel: s.station, category: 'CSA', text: '', fieldDamageOnly: false,
            };
            render();
          },
        }),
        h('button', {
          class: 'ghost tall ml-auto', type: 'button', text: t('noteToFta'),
          onClick: () => {
            state.noteSheet = { team: s.team || '', text: '' };
            render();
          },
        })
      )
    )
  );
}

// ---------- VIEW 4: FIELD SUPERVISOR (/fs, mockups 10-11) ----------
// Field Reset A–E card: Field Supervisor view, and the FTAA tablet when the FS is not around.
function renderResetCard(f, { collapsed = false } = {}) {
  const cur = f.current;
  const fr = cur?.field_reset;
  if (!fr) {
    return h('div', { class: 'fscard' },
      h('div', { class: 'hd' }, h('span', { class: 'n', text: f.name }), h('span', { class: 'm mono', text: t('noMatch') }))
    );
  }
  const done = fr.items.filter(i => i.state === 'OK' || i.state === 'NA').length;
  const total = fr.items.length;
  const expKey = 'reset_' + f.id;
  const expanded = state.expandedParents[expKey] ?? !collapsed;
  const matchLbl = cur.label;

  return h('div', { class: 'fscard' },
    h('div', { class: 'hd' },
      h('span', { class: 'n', text: f.name }),
      h('span', { class: 'm mono', text: matchLbl })
    ),
    h('div', { class: 'parent first' + (fr.complete ? ' ok' : '') },
      h('button', {
        class: 'caret-btn', type: 'button', 'aria-label': expanded ? t('collapse') : t('expand'),
        text: expanded ? '▾' : '▸',
        onClick: () => { state.expandedParents[expKey] = !expanded; render(); },
      }),
      h('div', null,
        h('div', { class: 'lbl', text: t('fieldResetDone') }),
        h('div', { class: 'sub2', text: `${done}/${total} · Field Reset Guide BIOBUZZ` })
      ),
      h('button', {
        class: 'b-ok', type: 'button', text: t('allOk'),
        onClick: () => sendAction('field_reset', {
          field: f.id, attempt: cur.id, state: fr.complete ? 'PENDING' : 'OK',
        }),
      }),
      h('button', {
        class: 'more flush', type: 'button', text: t('moreDetails'),
        onClick: () => {
          state.detailSheet = {
            kind: 'reset', fieldId: f.id, attemptId: cur.id, itemId: null,
            labelKey: 'resetDetailTitle',
            detailKey: 'resetDetailHelp',
            ref: 'Field Reset Guide BIOBUZZ v26-27.1',
            state: fr.complete ? 'OK' : 'PENDING',
          };
          render();
        },
      })
    ),
    expanded
      ? fr.items.map(it =>
          h('div', { class: 'subrow' + (it.state === 'OK' ? ' ok' : it.state === 'NA' ? ' na' : '') },
            h('span', { text: st(it.label) }),
            h('button', {
              class: 'b-ok', type: 'button', text: 'OK',
              onClick: () => sendAction('field_reset', {
                field: f.id, attempt: cur.id, item: it.id, state: it.state === 'OK' ? 'PENDING' : 'OK',
              }),
            }),
            h('button', {
              class: 'b-na', type: 'button', text: 'N/A',
              onClick: () => sendAction('field_reset', {
                field: f.id, attempt: cur.id, item: it.id, state: it.state === 'NA' ? 'PENDING' : 'NA',
              }),
            })
          )
        )
      : null
  );
}

function renderFieldSupervisor() {
  const fields = state.snap?.fields || [];
  if (state.fsTab === 'long') {
    const f = fields[state.fsFieldIdx] || fields[0];
    return renderLongChecklistView(f, false);
  }
  const ftc = state.snap?.external?.ftclive;

  const appBar = h('div', { class: 'app-bar' },
    h('span', { class: 'title', text: 'Field Supervisor' }),
    h('div', { class: 'seg seg-ml' },
      h('button', { class: 'on', type: 'button', text: t('resetPerMatch'), onClick: () => { state.fsTab = 'reset'; render(); } }),
      h('button', { type: 'button', text: t('longChecklist'), onClick: () => { state.fsTab = 'long'; render(); } })
    ),
    h('span', { class: 'who' }, h('i', { class: dotClass(ftc?.state) }), state.user?.name || 'Marco'),
    installButton(),
    languageToggle()
  );

  const cards = fields.map(renderResetCard);

  return h('div', { class: 'screen-full' },
    state.stale ? renderOfflineBar() : null,
    appBar,
    h('div', { class: 'pad-col' },
      cards,
      h('button', {
        class: 'danger self-start', type: 'button', text: t('fieldProblemButton'),
        onClick: () => openFieldProblemSheet(fields.find(x => x.current) || fields[0]),
      })
    )
  );
}

function renderLongChecklistView(f, fromTablet) {
  const fields = state.snap?.fields || [];
  const sc = f?.session_check;
  const items = sc?.items || [];
  const done = items.filter(i => i.state === 'OK' || i.state === 'NA').length;
  const total = items.length;
  const pct = total ? Math.round((done / total) * 100) : 0;
  const fill = h('i', { class: done === total ? 'done' : '' });
  fill.style.width = pct + '%';

  const appBar = fromTablet
    ? h('div', { class: 'app-bar' },
        h('button', {
          class: 'ghost', type: 'button', text: t('backToStations'),
          onClick: () => {
            state.tabletSessionMode = false;
            state.tabletSessionDismissed = true;
            render();
          },
        }),
        h('span', { class: 'title', text: t('longChecklist') }),
        h('span', { class: 'who', text: t('sessionStartField', { field: f.name }) }),
        languageToggle()
      )
    : h('div', { class: 'app-bar' },
        h('span', { class: 'title', text: 'Field Supervisor' }),
        h('div', { class: 'seg seg-ml' },
          h('button', { type: 'button', text: t('resetPerMatch'), onClick: () => { state.fsTab = 'reset'; render(); } }),
          h('button', { class: 'on', type: 'button', text: t('longChecklist'), onClick: () => { state.fsTab = 'long'; render(); } })
        ),
        h('span', { class: 'who', text: t('sessionField', { field: f.name }) }),
        languageToggle()
      );

  const listNodes = [];
  items.forEach((it, idx) => {
    const tpl = findTemplate('long', it.id);
    const children = it.children || [];
    const hasChildren = children.length > 0;
    const expKey = 'long_' + f.id + '_' + it.id;
    // Default expanded when pending and has children; collapsed when already OK
    const expanded = state.expandedParents[expKey] !== undefined
      ? state.expandedParents[expKey]
      : (hasChildren && it.state === 'PENDING');

    let sub2 = '';
    if (hasChildren) {
      const cd = children.filter(c => c.state === 'OK' || c.state === 'NA').length;
      const refShort = tpl?.ref ? ` · ${st(tpl.ref)}` : '';
      sub2 = `${cd}/${children.length}${refShort}`;
    } else if (it.id === 'displays') {
      sub2 = t('sessionOwnerHelp');
    }

    listNodes.push(
      h('div', { class: 'parent' + (idx === 0 ? ' first' : '') + (it.state === 'OK' ? ' ok' : it.state === 'NA' ? ' na' : '') },
        hasChildren
          ? h('button', {
              class: 'caret-btn', type: 'button', 'aria-label': expanded ? t('collapse') : t('expand'),
              text: expanded ? '▾' : '▸',
              onClick: () => { state.expandedParents[expKey] = !expanded; render(); },
            })
          : h('span', { class: 'caret-btn', text: '' }),
        h('div', null,
          h('div', { class: 'lbl', text: st(it.label) }),
          sub2 ? h('div', { class: 'sub2', text: sub2 }) : null
        ),
        h('button', {
          class: 'b-ok', type: 'button', text: hasChildren && it.state !== 'OK' ? t('allOk') : 'OK',
          onClick: () => sendAction('session_check', {
            field: f.id, item: it.id, state: it.state === 'OK' ? 'PENDING' : 'OK',
          }),
        }),
        h('button', {
          class: 'more flush', type: 'button', text: t('moreDetails'),
          onClick: () => {
            state.detailSheet = {
              kind: 'long', fieldId: f.id, itemId: it.id, label: it.label,
              detail: tpl?.detail, detailKey: 'sessionDetailFallback',
              ref: tpl?.ref || null, state: it.state,
            };
            render();
          },
        })
      )
    );

    if (hasChildren && expanded) {
      for (const ch of children) {
        listNodes.push(
          h('div', { class: 'subrow' + (ch.state === 'OK' ? ' ok' : ch.state === 'NA' ? ' na' : '') },
            h('span', { text: st(ch.label) }),
            h('button', {
              class: 'b-ok', type: 'button', text: 'OK',
              onClick: () => sendAction('session_check', {
                field: f.id, item: it.id, child: ch.id, state: ch.state === 'OK' ? 'PENDING' : 'OK',
              }),
            }),
            h('button', {
              class: 'b-na', type: 'button', text: 'N/A',
              onClick: () => sendAction('session_check', {
                field: f.id, item: it.id, child: ch.id, state: ch.state === 'NA' ? 'PENDING' : 'NA',
              }),
            })
          )
        );
      }
    }
  });

  return h('div', { class: 'screen-full' },
    state.stale ? renderOfflineBar() : null,
    appBar,
    h('div', { class: 'pad' },
      !fromTablet && fields.length > 1
        ? h('div', { class: 'flag-row' }, fields.map((fld, i) =>
            h('button', {
              class: 'ghost sm' + (i === state.fsFieldIdx ? ' on' : ''),
              type: 'button', text: fld.name,
              onClick: () => { state.fsFieldIdx = i; render(); },
            })
          ))
        : null,
      h('div', { class: 'progress' },
        h('span', { class: 'mono', text: `${done} / ${total}` }),
        h('div', { class: 'bar' }, fill)
      ),
      listNodes
    )
  );
}

// ---------- VIEW 5: HR PHONE (mockup 12) ----------
function renderHrPhone() {
  const fields = state.snap?.fields || [];
  const ftc = state.snap?.external?.ftclive;

  const cards = fields.map(f => {
    const cur = f.current;
    const stations = cur?.stations || [];
    const phase = computeMatchPhase(cur);
    const missing = stations.filter(s => s.status !== 'READY' && s.status !== 'NO_PARTICIPA').length;
    const resetMissing = cur?.field_reset && !cur.field_reset.complete;

    let fbCls = 'fb fta';
    let fbContent = t('ftaOwns');
    if (f.banner === 'RETURN_REQ') {
      fbCls = 'fb ret';
      fbContent = t('returnRequested');
    } else if (f.owner === 'HEAD_REFEREE') {
      fbCls = 'fb hr';
      if (phase) {
        fbContent = [t('phaseDuringMatch', { phase: phase.phase }), h('span', { class: 'mono', text: phase.timeText })];
      } else {
        fbContent = t('hrOwns');
      }
    } else if (f.banner === 'LISTO_PARA_HANDOFF') {
      fbCls = 'fb ready';
      fbContent = t('handoffReadyUpper');
    } else if (f.owner === 'UNKNOWN' || f.banner === 'UNKNOWN') {
      fbCls = 'fb fta';
      fbContent = t('ownerUnknown');
    } else {
      const parts = [];
      if (missing > 0) parts.push(t('missingCountLower', { count: missing }));
      if (resetMissing) parts.push('reset');
      fbContent = t('ftaOwns') + (parts.length ? ' · ' + parts.join(' + ') : '');
    }

    let acts = null;
    if (f.banner === 'RETURN_REQ') {
      acts = h('div', { class: 'two' },
        h('button', { class: 'yes', type: 'button', text: t('acceptReturn'), onClick: () => sendAction('ownership', { field: f.id, action: 'RETURN_ACCEPTED', attempt: cur?.id }) }),
        h('button', { class: 'no', type: 'button', text: t('reject'), onClick: () => sendAction('ownership', { field: f.id, action: 'RETURN_DECLINED', attempt: cur?.id }) })
      );
    } else if (f.owner === 'HEAD_REFEREE') {
      // One button for the HR (28-nov): the start comes from FTC Live.
      acts = h('button', {
        class: 'primary release-btn', type: 'button',
        onClick: () => sendAction('ownership', { field: f.id, action: 'ROBOTS_RELEASED', attempt: cur?.id }),
      }, h('span', { text: t('matchFinished') }), h('small', { text: t('collectRobots') }));
    }

    return h('div', { class: 'fieldcard' },
      h('div', { class: 'hd' },
        h('span', { class: 'n', text: f.name }),
        h('span', { class: 'm mono', text: cur?.label || '—' })
      ),
      h('div', { class: 'mini' },
        h('span', { class: 'ml red', text: t('redShort') }),
        h('span', { class: 'ml blue', text: t('blueShort') }),
        stations.map(s => {
          const c = s.status === 'READY' ? 'r'
            : (s.status === 'ISSUE' || s.status === 'NOT_ARRIVED') ? 'x'
            : s.status === 'NO_PARTICIPA' ? 'b' : 'p';
          return h('div', { class: `${c} mono`, text: s.status === 'NO_PARTICIPA' ? '—' : (s.team || '—') });
        })
      ),
      h('div', { class: fbCls }, fbContent),
      acts
    );
  });

  return h('div', { class: 'phone-wrap phone hr-wrap' },
    state.stale ? renderOfflineBar() : null,
    h('div', { class: 'app-bar' },
      h('span', { class: 'title', text: 'Head Referee' }),
      h('span', { class: 'who' }, h('i', { class: dotClass(ftc?.state) }), state.user?.name || 'HR'),
      installButton(),
      languageToggle()
    ),
    h('div', { class: 'pad' }, cards)
  );
}

// ---------- VIEW 6: FTA (mockups 14-17) ----------
function renderFtaTopBar() {
  const ftc = state.snap?.external?.ftclive;
  const nex = state.snap?.external?.nexus;
  const links = state.snap?.settings?.links || {};
  const tabs = [
    ['fields', 'FIELDs'],
    ['log', t('logTab')],
    ['report', t('reportTab')],
    ['users', t('peopleQrTab')],
    ['checklists', 'Checklists'],
    ['settings', t('settingsTab')],
  ];

  return h('div', { class: 'fta-top' },
    h('span', { class: 'title' }, brandMark(), 'FTC FieldOps'),
    state.snap?.mode === 'DEMO' ? h('span', { class: 'demo', text: 'DEMO' }) : null,
    h('div', { class: 'tabs' }, tabs.map(([id, lbl]) =>
      h('button', {
        class: state.ftaTab === id ? 'on' : '',
        type: 'button', text: lbl,
        onClick: () => {
          state.ftaTab = id;
          if (id === 'checklists' || id === 'users') initChecklistDraft();
          if (id === 'settings') initSettingsDraft();
          if (id === 'report') loadReport();
          render();
        },
      })
    )),
    h('div', { class: 'ext' },
      h('span', { class: 'src', title: sourceTitle(ftc) }, h('i', { class: dotClass(ftc?.state, ftc?.detail) }), 'FTC Live'),
      h('span', { class: 'src', title: sourceTitle(nex) }, h('i', { class: dotClass(nex?.state, nex?.detail) }), 'Nexus'),
      links.scoring_url
        ? h('a', { class: 'linkbtn', href: links.scoring_url, target: '_blank', rel: 'noopener', text: 'Scoring System ↗' })
        : null,
      links.nexus_url
        ? h('a', { class: 'linkbtn', href: links.nexus_url, target: '_blank', rel: 'noopener', text: 'Nexus ↗' })
        : null,
      soundButton(),
      installButton(),
      languageToggle()
    )
  );
}

// ---------- Pace of the cycle (FTA only) ----------
const PART_TEXT = { REVIEW: 'paceREVIEW', RESET: 'paceRESET', ENTRY: 'paceENTRY', CHECKLIST: 'paceCHECKLIST', START: 'paceSTART' };
const REASON_TEXT = {
  REFEREES: 'reasonREFEREES', SCORING: 'reasonSCORING', SYSTEM: 'reasonSYSTEM', FIELD: 'reasonFIELD', ROBOT: 'reasonROBOT', OTHER: 'reasonOTHER',
};

function fieldCycle(f) {
  return state.cycle?.fields?.find(x => x.id === f.id)?.cycle || null;
}

// How long a part has taken and how much it is over, on this device's clock: the server says
// from when it counts and from when it is late, so the seconds run between two answers.
function partClock(p) {
  const now = p.end ?? simNowMs();
  const open = p.end === null;
  const late = p.state === 'DONE_LATE' || p.state === 'LATE'
    || (p.state === 'RUNNING' && p.limit !== null && now > p.limit);
  return {
    late, open,
    spent: p.begin === null || p.begin > now ? null : (now - p.begin) / 1000,
    over: late && p.limit !== null ? (now - p.limit) / 1000 : 0,
  };
}

const plusTime = seconds => (seconds < 0 ? '-' : '+') + fmtMMSS(Math.abs(seconds), false);

function paceTimes(p) {
  if (!p.times_today) return '';
  return t('paceTimes', { count: p.times_today }) + (p.in_a_row > 1 ? t('paceInARow', { count: p.in_a_row }) : '');
}

function paceMissing(f, c) {
  const rest = c.rest_until !== null && c.rest_until > simNowMs() && c.missing !== 'REVIEW'
    ? t('paceRest', { time: fmtMMSS(Math.ceil((c.rest_until - simNowMs()) / 1000), false) }) : null;
  const byMode = {
    NO_DATA: () => t('paceNoSource'), BREAK: () => t('paceBreak'), WAITING: () => t('paceWaiting'),
    ABORTED: () => t('paceAborted', { match: c.after }),
  }[c.mode];
  if (byMode) return byMode();
  if (!c.missing) return c.mode === 'TIMES' && c.parts[0].end !== null ? t('paceTimesOnly') : t('pacePlaying', { match: c.after });
  if (c.parts.find(p => p.part === c.missing)?.state === 'NO_DATA') return t('paceLostSignal');
  const stations = (f.current?.stations || []).filter(s => !['READY', 'NO_PARTICIPA'].includes(s.status));
  const text = {
    REVIEW: () => t('paceMissingReview'),
    RESET: () => t(c.reset_unmarked ? 'paceMissingResetTap' : 'paceMissingReset'),
    ENTRY: () => t('paceMissingEntry'),
    CHECKLIST: () => t('paceMissingChecklist', { stations: stations.length
      ? stations.map(s => s.station + (s.first_pending ? ` (${st(s.first_pending)})` : '')).join(', ') : t('paceCHECKLIST') }),
    START: () => t(f.owner === 'HEAD_REFEREE' ? 'paceMissingStartHr' : 'paceMissingStartFtaa'),
  }[c.missing]();
  return rest ? `${rest} · ${text}` : c.mode === 'TIMES' ? `${text} · ${t('paceTimesOnly')}` : text;
}

// The late part the FTA is asked about: the one they tapped, the one that holds the START, or the
// last late one. While the next MATCH is played, those of the cycle that just ended.
function paceQuestion(f, c) {
  const late = parts => parts.filter(p => p.attempt && partClock(p).late);
  const latest = parts => parts.findLast(p => !p.reason) || parts.at(-1);
  const running = late(c.parts);
  if (running.length) {
    const chosen = running.find(p => state.cyclePart[f.id] === `${c.after} ${p.part}`);
    return { part: chosen || running.find(p => p.part === c.missing) || latest(running), match: null };
  }
  const index = state.cycle.fields.findIndex(x => x.id === f.id);
  const last = state.cycle.rows.findLast(r => r.field === index);
  const part = last && last.label === c.after ? latest(late(last.parts)) : null;
  return part ? { part, match: last.label } : null;
}

function renderPace(f) {
  const c = fieldCycle(f);
  if (!c) return null;
  const cells = c.parts.map(p => {
    const clock = partClock(p);
    const target = p.target ? t('paceOf', { time: fmtMMSS(p.target / 1000, false) }) : '';
    let note = target;
    if (p.state === 'NO_DATA') note = t('paceNoData');
    else if (clock.late) note = plusTime(clock.over) + (p.part === 'RESET' && clock.open ? ` ${t('paceUnmarked')}` : '');
    else if (!clock.open) note = `✓ ${target}`.trim();
    const cls = 'pace-part' + (clock.late ? ' late' : '') + (clock.open ? '' : ' done') + (c.missing === p.part ? ' now' : '');
    const body = [
      h('span', { class: 'n', text: t(PART_TEXT[p.part]) }),
      h('span', { class: 'v mono', text: clock.spent === null || p.state === 'NO_DATA' ? '—' : fmtMMSS(clock.spent, false) }),
      h('span', { class: 'o', text: note }),
    ];
    return clock.late && p.attempt
      ? h('button', { class: cls, type: 'button', title: paceTimes(p), onClick: () => { state.cyclePart[f.id] = `${c.after} ${p.part}`; render(); } }, body)
      : h('div', { class: cls }, body);
  });

  // With one FIELD the next MATCH is not loaded yet while the last one is reviewed.
  const line = c.label ? [`${c.after} → ${c.label}`] : [];
  if (c.estimate !== null) {
    const estimate = Math.max(c.estimate, simNowMs());
    line.push(t('paceEstimate', { time: fmtClockHHMM(new Date(estimate).toISOString()) }));
    if (c.due !== null && estimate - c.due >= 1000) line.push(t('paceLate', { time: plusTime((estimate - c.due) / 1000) }));
  }
  const compare = [];
  if (state.cycle.usual_ms) compare.push(t('paceUsual', { time: fmtMMSS(state.cycle.usual_ms / 1000, false) }));
  if (c.plan) compare.push(t('pacePlan', { time: fmtMMSS(c.plan / 1000, false) }));
  if (compare.length) line.push(compare.join(', '));
  if (c.restarted) line.push(t('paceRestarted'));
  if (c.score_changed) line.push(t('paceScoreChanged'));

  const ask = paceQuestion(f, c);
  const names = ask && { part: t(PART_TEXT[ask.part.part]), match: ask.match };
  const mark = reason => sendAction('delay_reason', {
    field: state.cycle.fields[ask.part.field]?.id ?? f.id, attempt: ask.part.attempt, part: ask.part.part, reason,
  }).then(pollCycle);
  return h('div', { class: 'pace' + (c.alarm ? ' alarm' : '') },
    h('div', { class: 'pace-parts' }, cells),
    h('div', { class: 'pace-missing' }, h('span', { text: paceMissing(f, c) }),
      c.missing === 'ENTRY' && f.current && !f.current.match_started_at
        ? h('button', { class: 'linkbtn', type: 'button', text: t('teamsIn'),
            onClick: () => sendAction('teams_in', { field: f.id, attempt: f.current.id, on: true }).then(pollCycle) })
        : null),
    line.length ? h('div', { class: 'pace-line', text: line.join(' · ') }) : null,
    ask ? h('div', { class: 'pace-why' },
      h('span', { text: ask.match ? t('paceWhyOf', names) : t('paceWhy', names) }),
      Object.keys(REASON_TEXT).map(reason => h('button', {
        type: 'button', class: ask.part.reason === reason ? 'on' : '', 'aria-pressed': String(ask.part.reason === reason),
        text: t(REASON_TEXT[reason]), onClick: () => mark(ask.part.reason === reason ? null : reason),
      }))) : null
  );
}

// One pill per late part of the running cycle, with how often it has happened today.
function paceAlerts(f) {
  const c = fieldCycle(f);
  if (!c) return [];
  return c.parts.map(p => ({ p, clock: partClock(p) })).filter(x => x.clock.late).map(({ p, clock }) => {
    const where = (state.snap?.fields || []).length > 1 ? `${f.name} · ` : '';
    return `${where}${t(PART_TEXT[p.part])} ${plusTime(clock.over)}` + (p.times_today ? ` · ${paceTimes(p)}` : '');
  });
}

// Sounds once per MATCH, when its estimated START goes more than 3 minutes over.
function cycleSoundCheck() {
  const now = (state.cycle?.fields || []).map(x => x.cycle).filter(c => c?.alarm).map(c => `${c.after}>${c.label}:${c.began}`);
  const before = state.cycleSounded;
  state.cycleSounded = new Set([...(before || []), ...now]);
  if (before && soundOn() && now.some(key => !before.has(key))) { window.beep(); state.soundFlash = Date.now(); }
}

function collectFtaAlerts() {
  const pills = [];
  for (const f of state.snap?.fields || []) pills.push(...paceAlerts(f));
  for (const f of state.snap?.fields || []) {
    const cur = f.current;
    if (cur) {
      for (const s of cur.stations || []) {
        if (s.status === 'NOT_ARRIVED') {
          const tm = s.not_arrived_since ? fmtMMSS(elapsedSec(s.not_arrived_since), false) : '';
          pills.push(t('absentAlert', { field: f.name, station: s.station, time: tm }).trim());
        }
        if ((s.alerts || []).includes('TRIAGE_LONG')) {
          pills.push(`${f.name} · ISSUE ${s.station} > 2 min`);
        }
      }
    }
    for (const is of openFieldProblems(f)) {
      const pr = PRIORITIES.find(q => q.id === is.priority);
      pills.push(t('fieldProblemAlert', { field: f.name, priority: pr ? t(pr.label).toUpperCase() + ' · ' : '', problem: fieldProblemText(is) }));
    }
    if (f.schedule?.state === 'DELAYED') {
      const src = f.schedule.source === 'NEXUS' ? ' (Nexus)' : ' (manual)';
      pills.push(t('delayedAlert', { field: f.name, minutes: Math.abs(f.schedule.delta_min || 0), source: src }));
    }
    if ((f.alerts || []).includes('SOURCE_MISMATCH')) {
      pills.push(t('matchMismatchAlert', { field: f.name }));
    }
    if ((f.alerts || []).includes('CYCLE_LONG')) {
      pills.push(t('longCycleAlert', { field: f.name }));
    }
    if ((f.alerts || []).includes('HANDOFF_SLOW')) {
      pills.push(t('handoffWaitAlert', { field: f.name }));
    }
    if ((f.alerts || []).includes('HR_LONG')) {
      pills.push(t('releaseWaitAlert', { field: f.name }));
    }
  }
  const lag = nexusQueueBehind();
  if (lag) pills.push(t('nexusQueueBehindAlert', lag));
  // A source in ERROR, or OK but reporting a problem (e.g. a MATCH it could not read): say so.
  // STALE (often just silence between MATCHES) stays on the amber dot and its tooltip.
  for (const [name, src] of [['FTC Live', state.snap?.external?.ftclive], ['Nexus', state.snap?.external?.nexus]]) {
    if (src?.detail && (src.state === 'ERROR' || src.state === 'OK')) {
      pills.push(t('sourceAlert', { source: name, state: src.state, detail: st(src.detail) }));
    }
  }
  return pills;
}

function renderFtaMain() {
  if (state.tabletStation) {
    const sf = (state.snap?.fields || []).find(x => x.id === state.tabletStation.fieldId);
    if (sf) {
      return renderStationScreen(sf, state.tabletStation.stationIdx, () => {
        state.tabletStation = null;
        render();
      });
    }
  }

  const alerts = collectFtaAlerts();
  const fields = state.snap?.fields || [];

  const fieldCols = fields.map(f => {
    const cur = f.current;
    const phase = computeMatchPhase(cur);
    const fr = cur?.field_reset;
    const frDone = fr ? fr.items.filter(i => i.state === 'OK' || i.state === 'NA').length : 0;
    const frTot = fr ? fr.items.length : 5;

    let headSub;
    if (phase) {
      headSub = [t('phaseDuringMatch', { phase: phase.phase }), h('span', { class: 'mono', text: phase.timeText })];
    } else {
      const parts = [!cur ? t('noMatch') : cur.source === 'MANUAL' ? 'Manual' : cur.source === 'PLANNED' ? t('awaitingBracket') : 'FTC Live'];
      if (f.delegate) parts.push(f.delegate.name);
      if (fr) parts.push(t('resetProgressShort', { done: frDone, total: frTot }));
      headSub = parts.join(' · ');
    }

    let ownCls = 'own-strip';
    let ownText = t('ftaOwns');
    const ownBtns = [];
    if (f.banner === 'RETURN_REQ') {
      ownCls += ' ret';
      ownText = t('returnPending');
      ownBtns.push(
        h('button', { type: 'button', text: t('robotsReleased'), class: 'main', onClick: () => sendAction('ownership', { field: f.id, action: 'ROBOTS_RELEASED', attempt: cur?.id }) })
      );
    } else if (f.owner === 'HEAD_REFEREE') {
      ownCls += ' hr';
      ownText = t('hrOwns');
      ownBtns.push(
        h('button', { type: 'button', text: t('requestField'), onClick: () => sendAction('ownership', { field: f.id, action: 'REQUEST_RETURN', attempt: cur?.id }) }),
        h('button', { type: 'button', text: t('robotsReleased'), class: 'main', onClick: () => sendAction('ownership', { field: f.id, action: 'ROBOTS_RELEASED', attempt: cur?.id }) }),
        takeBackButton(f),
        f.hr_previous_match
          ? h('button', { type: 'button', text: t('handoffDone'), onClick: () => sendAction('ownership', { field: f.id, action: 'HANDOFF', attempt: cur?.id }) })
          : null
      );
    } else {
      if (f.owner === 'UNKNOWN' || f.banner === 'UNKNOWN') {
        ownText = t('ownerUnknown');
        ownBtns.push(
          h('button', {
            type: 'button', text: t('confirmFta'),
            onClick: () => sendAction('ownership', { field: f.id, action: 'CONFIRM_FTA', attempt: cur?.id }),
          })
        );
      } else if (f.banner === 'LISTO_PARA_HANDOFF') {
        ownCls += ' ready';
        ownText = t('handoffReady');
      }
      ownBtns.push(
        h('button', {
          type: 'button', text: t('editMatch'),
          onClick: () => {
            state.editMatchModal = {
              fieldId: f.id, attemptId: cur?.id,
              label: cur?.label || '',
              teams: (cur?.stations || []).map(s => s.team || ''),
            };
            render();
          },
        }),
        h('button', {
          type: 'button', text: t('handoffDone'),
          class: f.banner === 'LISTO_PARA_HANDOFF' ? 'main' : '',
          onClick: () => sendAction('ownership', { field: f.id, action: 'HANDOFF', attempt: cur?.id }),
        })
      );
    }

    const stationRows = (cur?.stations || []).map((s, idx) => {
      const color = idx < 2 ? 'red' : 'blue';
      let cls = 'strow';
      let mid = [];
      let right = t('stationMissing');
      if (s.status === 'READY') {
        cls += ' ready';
        right = t('done');
      } else if (s.status === 'NOT_ARRIVED') {
        cls += ' issue';
        const extras = [t('robotAbsent')];
        if ((s.alerts || []).includes('FIRST_TIME')) extras.push(t('firstTimeLower'));
        mid = [extras.join(' · ')];
        right = s.not_arrived_since ? fmtMMSS(elapsedSec(s.not_arrived_since), false) : '0:00';
      } else if (s.status === 'ISSUE') {
        cls += ' issue';
        const cat = s.issue ? (categoryLabel(s.issue.category)) : '';
        mid = [`${cat} · `, h('b', { text: s.issue?.text || '' })];
        right = ['ISSUE ', h('span', { class: 'mono', text: s.issue_since ? fmtMMSS(elapsedSec(s.issue_since), true) : '00:00' })];
      } else if (s.status === 'WAITING') {
        cls += ' pending';
        mid = [t('waitingFtcLive')];
        right = t('stationLoading');
      } else if (s.status === 'NO_PARTICIPA') {
        cls += ' bypass';
        mid = [s.team ? t('stationBypassed') : t('noTeam')];
        right = t('stationBypassed');
      } else {
        cls += ' pending';
        const pendItems = s.items.filter(i => i.state === 'PENDING').map(i =>
          i.id === 'hubs' ? t('hubLeds') : i.id === 'ds' ? 'DS' : st(i.label)
        );
        if (pendItems.length) {
          mid.push(t('missingItemPrefix'), h('b', { text: pendItems[0] }));
          if (pendItems.length > 1) mid.push(', ' + pendItems.slice(1).join(', '));
        }
        if ((s.alerts || []).includes('NOTE')) mid.push(' · 📝');
        right = t('stationMissing');
      }

      return h('button', {
        class: cls, type: 'button',
        onClick: () => {
          state.tabletStation = { fieldId: f.id, stationIdx: idx };
          render();
        },
      },
        h('span', { class: `p ${color}`, text: s.station }),
        h('span', { class: 't mono', text: s.status === 'NO_PARTICIPA' ? '—' : (s.team || '—') }),
        h('span', { class: 'w' }, mid),
        h('span', { class: 's' }, right)
      );
    });

    const m = f.metrics;
    // The strip already has the cycle, from START to START.
    const metricsEl = m && !fieldCycle(f)
      ? h('div', { class: 'metrics' },
          t('averageCycle'), h('b', { text: m.cycle_avg_s ? fmtMMSS(m.cycle_avg_s, false) : '—' }),
          t('lastCycle'), h('b', { text: m.last_cycle_s ? fmtMMSS(m.last_cycle_s, false) : '—' }),
          t('matchesToday'), h('b', { text: String(m.matches_today ?? 0) })
        )
      : null;

    return h('div', { class: 'fcol' },
      h('div', { class: 'hd' },
        h('span', { class: 'n', text: f.name }),
        h('span', { class: 'm mono', text: cur?.label || '—' }),
        h('span', { class: 's' }, headSub)
      ),
      h('div', { class: ownCls }, ownText, h('div', { class: 'acts' }, ownBtns)),
      renderPace(f),
      stationRows,
      openFieldProblems(f).map(is => h('div', { class: 'fp-row' + (is.priority ? ' ' + is.priority.toLowerCase() : '') },
        h('span', null, t('fieldProblemSummary', { problem: fieldProblemText(is) }), photoThumbs(is),
          prioritySeg(is.priority || null, pr => sendAction('issue_priority', { field: f.id, issue: is.id, priority: pr }), true)),
        h('span', { class: 'fp-acts' },
          photoButton(files => attachPhotos(f.id, is.id, files)),
          h('button', { class: 'linkbtn', type: 'button', text: t('resolved'),
            onClick: () => sendAction('resolve', { field: f.id, issue: is.id }) })))),
      metricsEl,
      fieldProblemButton(f, 'linkbtn fp-fta')
    );
  });

  // Scratchpad sidebar
  // Drafts live in state: with morph() the textarea node survives renders but handlers are replaced.
  const scratchList = [...(state.snap?.scratch || [])].reverse();
  const side = h('div', { class: 'side' },
    h('button', {
      class: 'danger report-robot', type: 'button', text: t('reportRobotIcon'),
      onClick: () => {
        state.issueSheet = { teamReport: true, team: '', category: 'CSA', text: '', stationLabel: 'Robot', fieldDamageOnly: false };
        render();
      },
    }),
    renderWatchList(),
    h('div', { class: 'h', text: 'Scratchpad' }),
    h('textarea', {
      class: 'ta', placeholder: t('scratchPlaceholder'), 'aria-label': t('scratchNote'),
      value: state.scratchText || '',
      onInput: e => { state.scratchText = e.target.value; },
    }),
    h('div', { class: 'row2' },
      h('input', {
        class: 'input h52 flex1', placeholder: t('optionalTeamPlaceholder'), 'aria-label': t('optionalTeam'),
        value: state.scratchTeam || '',
        onInput: e => { state.scratchTeam = e.target.value; },
      }),
      h('button', {
        class: 'save-btn', type: 'button', text: t('save'),
        onClick: async () => {
          const text = (state.scratchText || '').trim();
          if (!text) return;
          const res = await sendAction('scratch', { text, team: (state.scratchTeam || '').trim() || null });
          if (res) { state.scratchText = ''; state.scratchTeam = ''; render(); }
        },
      })
    ),
    scratchList.map(n =>
      h('div', { class: 'nt' },
        h('div', { class: 'meta' },
          h('span', { class: 'mono', text: fmtClockHHMM(n.at) }),
          n.team ? [' · ', h('span', { class: 'mono', text: n.team })] : null
        ),
        n.text
      )
    ),
    h('div', { class: 'attr' }, t('queueScheduleSource'), h('u', { text: 'Nexus' }))
  );

  const nf = fields.length <= 1 ? 'nf-1' : fields.length === 2 ? 'nf-2' : fields.length === 3 ? 'nf-3' : 'nf-many';
  return h('div', { class: `ftaview ${nf}` + (alerts.length ? ' has-alerts' : '') },
    renderFtaTopBar(),
    alerts.length
      ? h('div', { class: 'alertbar' }, h('b', { text: t('alerts') }), alerts.map(a => h('span', { class: 'pill', text: a })))
      : null,
    fieldCols,
    side
  );
}

function initSettingsDraft() {
  const s = state.snap?.settings || {};
  state.settingsDraft = {
    scoring_url: s.links?.scoring_url || '',
    nexus_url: s.links?.nexus_url || '',
    timer_mode: s.timer_mode || 'PHASE',
    quals_start: s.schedule_manual?.quals_start || '11:30',
    cycle_min: String(s.schedule_manual?.cycle_min ?? 7.0),
    // FIELD for MATCHES FTC Live sends with field 0 (finals). null: leave them out.
    unassigned_field: s.unassigned_field === undefined ? 1 : s.unassigned_field,
  };
}

// FTC Live FIELD number from a FIELD name's last word ("FIELD 3" -> 3).
function fieldNumber(name) {
  const last = String(name || '').trim().split(' ').pop();
  return /^\d+$/.test(last) && Number(last) > 0 ? Number(last) : null;
}

function renderIssuesAndTimelineColumn() {
  const openIssues = [];
  for (const f of state.snap?.fields || []) {
    for (const iss of f.issues || []) {
      if (!iss.closed) openIssues.push({ field: f, issue: iss });
    }
  }
  const pits = { id: 'PITS', name: 'Pits' };
  for (const iss of state.snap?.pit_issues || []) {
    if (!iss.closed) openIssues.push({ field: pits, issue: iss });
  }
  const f1 = (state.snap?.fields || [])[0];
  const tl = [...(f1?.timeline || [])].reverse();

  return h('div', null,
    h('div', { class: 'h2', text: t('openIssues') }),
    openIssues.length
      ? openIssues.map(({ field: f, issue: iss }) => {
          const obs = (iss.observations || [])[0];
          const stName = iss.station != null ? STATION_NAMES[iss.station] : null;
          const cat = categoryLabel(iss.category);
          const headParts = [f.name];
          if (stName) headParts.push(stName);
          const headNodes = [headParts.join(' · ')];
          if (iss.team) headNodes.push(' · ', h('span', { class: 'mono', text: iss.team }));
          headNodes.push(` · ${cat}`);

          const subParts = [obs?.text || ''];
          if (iss.station != null && obs?.at) subParts.push(fmtMMSS(elapsedSec(obs.at), true));
          else if (obs?.actor?.name) subParts.push(t('reportedBy', { name: obs.actor.name }), fmtClockHHMM(obs.at));
          subParts.push(iss.assignee ? t('assignedTo', { name: iss.assignee.name }) : t('unassigned'));

          return h('div', { class: 'issue-li' },
            h('div', null, ...headNodes, h('small', { text: subParts.filter(Boolean).join(' · ') }), photoThumbs(iss)),
            h('div', { class: 'issue-acts' },
              photoButton(files => attachPhotos(f.id, iss.id, files)),
              iss.category === 'CSA' && !iss.assignee && f.id !== 'PITS'
                ? h('button', {
                    class: 'linkbtn', type: 'button', text: t('assignCsa'),
                    onClick: () => sendAction('observe', { field: f.id, issue: iss.id, text: t('assignedCsa', {}, 'es'), claim: true, assignee_name: 'CSA' }),
                  })
                : null,
              h('button', {
                class: 'linkbtn', type: 'button', text: t('resolve'),
                onClick: () => sendAction('resolve', { field: f.id, issue: iss.id }),
              })
            )
          );
        })
      : h('div', { class: 'empty-msg', text: t('noOpenIssues') }),
    h('div', { class: 'h2 h2-mt', text: t('fieldLog', { field: f1?.name || 'FIELD 1' }) }),
    tl.length
      ? tl.map(row =>
          h('div', { class: 'tl' },
            h('span', { class: 'mono', text: fmtClockHHMM(row.at) }),
            h('span', { text: row.text })
          )
        )
      : h('div', { class: 'empty-msg', text: t('noEvents') })
  );
}

function renderFtaSettings() {
  if (!state.settingsDraft) initSettingsDraft();
  const d = state.settingsDraft;
  const lastBkp = state.snap?.settings?.last_backup_at;
  const timing = state.snap?.settings?.match_timing || { auto_s: 30, transition_s: 8, teleop_s: 120 };

  return h('div', { class: 'fta-shell' },
    renderFtaTopBar(),
    h('div', { class: 'setgrid' },
      h('div', null,
        h('div', { class: 'h2', text: 'Links' }),
        h('div', { class: 'field-l', text: 'Scoring System (FTC Live)' }),
        h('input', {
          class: 'input mono flush', value: d.scoring_url, 'aria-label': t('scoringUrl'),
          onInput: e => { d.scoring_url = e.target.value; },
        }),
        h('div', { class: 'field-l', text: 'Nexus' }),
        h('input', {
          class: 'input flush', value: d.nexus_url, 'aria-label': t('nexusUrl'),
          onInput: e => { d.nexus_url = e.target.value; },
        }),
        h('div', { class: 'h2 h2-mt', text: t('matchTimer') }),
        h('div', { class: 'seg' },
          h('button', { class: d.timer_mode === 'PHASE' ? 'on' : '', type: 'button', text: t('timerWithPhase'), onClick: () => { d.timer_mode = 'PHASE'; render(); } }),
          h('button', { class: d.timer_mode === 'ELAPSED' ? 'on' : '', type: 'button', text: t('elapsedOnly'), onClick: () => { d.timer_mode = 'ELAPSED'; render(); } })
        ),
        h('div', { class: 'field-l' },
          'AUTO ', h('span', { class: 'mono', text: `${timing.auto_s} s` }),
          t('transitionTiming'), h('span', { class: 'mono', text: `${timing.transition_s} s` }),
          ' · TELEOP ', h('span', { class: 'mono', text: fmtMMSS(timing.teleop_s, false) }),
          ' (Competition Manual TU09 §10.1)'
        ),
        h('div', { class: 'h2 h2-mt', text: t('fallbackSchedule') }),
        h('div', { class: 'field-pair' },
          h('div', null,
            h('div', { class: 'field-l', text: t('qualificationStart') }),
            h('input', {
              class: 'input mono flush', value: d.quals_start, placeholder: '11:30',
              'aria-label': t('qualificationStartTime'),
              onInput: e => { d.quals_start = e.target.value; },
            })
          ),
          h('div', null,
            h('div', { class: 'field-l', text: t('targetCycle') }),
            h('input', {
              class: 'input mono flush', value: d.cycle_min, placeholder: '7.0',
              'aria-label': t('cycleMinutes'),
              onInput: e => { d.cycle_min = e.target.value; },
            })
          )
        ),
        h('div', { class: 'h2 h2-mt', text: t('unassignedField') }),
        h('div', { class: 'seg' },
          (state.snap?.fields || []).map(f => [f, fieldNumber(f.name)]).filter(([, n]) => n).map(([f, n]) =>
            h('button', { class: d.unassigned_field === n ? 'on' : '', type: 'button', text: f.name, onClick: () => { d.unassigned_field = n; render(); } })
          ),
          h('button', { class: d.unassigned_field === null ? 'on' : '', type: 'button', text: t('unassignedNone'), onClick: () => { d.unassigned_field = null; render(); } })
        ),
        h('div', { class: 'field-l', text: t('unassignedFieldHelp') }),
        h('button', {
          class: 'primary compact', type: 'button', text: t('saveSettings'),
          onClick: () => sendAction('event_settings', {
            links: { scoring_url: d.scoring_url.trim(), nexus_url: d.nexus_url.trim() },
            timer_mode: d.timer_mode,
            schedule_manual: { quals_start: d.quals_start.trim(), cycle_min: Number(d.cycle_min) || 7.0 },
            unassigned_field: d.unassigned_field,
          }),
        }),
        h('div', { class: 'h2 h2-mt', text: t('backup') }),
        h('div', { class: 'backup-row' },
          h('button', {
            class: 'ghost', type: 'button', text: t('backupNow'),
            onClick: async () => {
              showToast(t('backingUp'), '', 0);
              try {
                const { data } = await apiFetch('backup', { method: 'POST', body: {} });
                state.backupInfo = data.path;
                await pollOnce(true);
                showToast(t('backupSaved', { path: data.path }), 'ok', 4000);
              } catch (err) {
                showToast(err.message || t('backupError'), 'err', 4000);
              }
            },
          }),
          h('span', { class: 'backup-meta' },
            t('lastBackup'),
            h('span', { class: 'mono', text: lastBkp ? fmtClockHHMM(lastBkp) : '—' }),
            t('verifiedSuffix')
          )
        ),
        h('div', { class: 'backup-row mt-18' },
          h('button', { class: 'ghost sm', type: 'button', text: t('signOut'), onClick: () => logout() })
        )
      ),
      renderIssuesAndTimelineColumn()
    )
  );
}


// ---------- Equipos a vigilar (FTA) ----------
// Teams with ISSUES or scratchpad notes today, the ones on a FIELD right now first.
function watchList() {
  const fields = state.snap?.fields || [];
  const byTeam = new Map();
  const entry = team => {
    if (!byTeam.has(team)) byTeam.set(team, { team, issues: 0, open: 0, cats: new Set(), notes: 0, onField: null });
    return byTeam.get(team);
  };
  for (const f of fields) {
    for (const is of f.issues || []) {
      if (!is.team) continue;
      const e = entry(is.team);
      e.issues += 1;
      if (!is.closed) e.open += 1;
      e.cats.add(categoryLabel(is.category));
    }
  }
  for (const n of state.snap?.scratch || []) if (n.team) entry(String(n.team).trim()).notes += 1;
  for (const f of fields) {
    (f.current?.stations || []).forEach((st, i) => {
      if (st.team && byTeam.has(st.team)) byTeam.get(st.team).onField = `${f.name} · ${STATION_NAMES[i]} · ${f.current.label}`;
    });
  }
  return [...byTeam.values()].sort((a, b) =>
    (b.onField ? 1 : 0) - (a.onField ? 1 : 0) || b.open - a.open || (b.issues + b.notes) - (a.issues + a.notes));
}

function renderWatchList() {
  const list = watchList();
  return h('div', { class: 'watch' },
    h('div', { class: 'h', text: t('watchTeams') }),
    list.length
      ? list.slice(0, 8).map(e => h('div', { class: 'watch-row' + (e.onField ? ' now' : '') },
          h('span', { class: 'mono t', text: e.team }),
          h('span', { class: 'w' },
            [e.issues ? `${e.issues} ISSUE${e.issues > 1 ? 'S' : ''}` : null,
             e.open ? t('openCount', { count: e.open, suffix: e.open > 1 ? 's' : '' }) : null,
             e.notes ? t('noteCount', { count: e.notes, suffix: e.notes > 1 ? 's' : '' }) : null].filter(Boolean).join(' · '),
            e.cats.size ? h('small', { text: [...e.cats].join(', ') }) : null,
            e.onField ? h('small', { class: 'nowtag', text: t('onFieldNow', { field: e.onField }) }) : null
          )
        ))
      : h('div', { class: 'empty-msg', text: t('emptyWatchList') })
  );
}

// ---------- Reporte del día (FTA) ----------
async function loadReport() {
  if (!state.eventId) return;
  state.report = { loading: true };
  try {
    const [{ data }, cycle] = await Promise.all([
      apiFetch(`export/${encodeURIComponent(state.eventId)}`, { timeout: 8000 }),
      apiFetch(`cycle/${encodeURIComponent(state.eventId)}`, { timeout: 8000 }).then(r => r.data, () => null),
    ]);
    state.report = { event: data.event, cycle, at: Date.now() };
  } catch (err) {
    state.report = { error: err.message || t('eventReadError') };
  }
  render();
}

function reportModel(ev) {
  const fieldsSnap = state.snap?.fields || [];
  const fields = (ev.fields || []).map(f => {
    const played = (f.attempts || []).filter(a => a.match_started_at);
    const snapF = fieldsSnap.find(x => x.id === f.id);
    return { name: f.name, played: played.length, last: played.at(-1)?.label || '—', metrics: snapF?.metrics || {} };
  });
  const labelOf = new Map();
  for (const f of ev.fields || []) for (const a of f.attempts || []) labelOf.set(a.id, a.label);
  const issues = [];
  for (const f of ev.fields || []) for (const is of f.issues || []) {
    const first = (is.observations || [])[0];
    issues.push({
      at: first?.at || '', field: f.name, match: labelOf.get(is.attempt) || '—',
      station: is.station === null || is.station === undefined ? 'FIELD' : STATION_NAMES[is.station],
      team: is.team || '—', cat: categoryLabel(is.category),
      text: first?.text || '', closed: is.closed,
    });
  }
  // ISSUEs reported from the pits ('Reportar robot'), not tied to a FIELD or MATCH.
  for (const is of ev.pit_issues || []) {
    const first = (is.observations || [])[0];
    issues.push({
      at: first?.at || '', field: 'Pits', match: '—', station: '—',
      team: is.team || '—', cat: categoryLabel(is.category),
      text: first?.text || '', closed: is.closed,
    });
  }
  issues.sort((a, b) => a.at.localeCompare(b.at));
  const notes = [...(ev.scratch || [])].sort((a, b) => (a.at || '').localeCompare(b.at || ''));
  return { fields, issues, notes };
}

// ---------- Pace of the cycle in the report: the rows and sums of the API, as they come ----------
const seconds = ms => (ms === null || ms === undefined ? '' : Math.round(ms / 1000));

function rowPart(p) {
  const spent = p.state === 'NO_DATA' || p.end === null || p.begin === null ? null : Math.max(0, p.end - p.begin);
  return { spent, over: p.state === 'DONE_LATE' && p.limit !== null ? p.end - p.limit : null, reason: p.reason };
}

function cycleRow(cycle, r) {
  const total = r.started - r.began;
  return { from: r.after, to: r.label || '', field: cycle.fields[r.field]?.name || '', at: new Date(r.started).toISOString(),
    total, plan: r.plan, over: r.plan === null ? null : total - r.plan, parts: r.parts.map(rowPart), raw: r };
}

function cycleTotalText(sum) {
  const params = { count: sum.cycles, time: plusTime(sum.over_plan_ms / 1000) };
  return sum.cycles === 1 ? t('cycleTotalOne', params) : t('cycleTotal', params);
}

function cycleReasonsText(sum) {
  return [...Object.keys(REASON_TEXT), 'NONE'].filter(reason => sum.reasons[reason])
    .map(reason => `${t(reason === 'NONE' ? 'reasonNONE' : REASON_TEXT[reason])} ${sum.reasons[reason]}`).join(' · ');
}

function cycleCsv(cycle) {
  const names = Object.keys(PART_TEXT).map(p => p.toLowerCase());
  const head = ['from', 'to', 'field', 'start_utc', 'cycle_s', 'plan_s', 'over_plan_s',
    ...names.flatMap(n => [`${n}_s`, `${n}_over_s`, `${n}_reason`]), 'restarted', 'score_changed'];
  const cell = value => {
    const text = String(value ?? '');
    // A name that starts like a formula must open as text in a spreadsheet.
    const safe = typeof value === 'string' && /^[=+\-@\t]/.test(text) ? `'${text}` : text;
    return /[",\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
  };
  const rows = cycle.rows.map(r => cycleRow(cycle, r)).map(r => [r.from, r.to, r.field, r.at, seconds(r.total), seconds(r.plan), seconds(r.over),
    ...r.parts.flatMap(p => [seconds(p.spent), seconds(p.over), p.reason || '']), r.raw.restarted, r.raw.score_changed]);
  return [head, ...rows].map(line => line.map(cell).join(',')).join('\r\n') + '\r\n';
}

function downloadFile(name, text, type) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([text], { type }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 2000);
}

function renderCycleReport(cycle) {
  if (!cycle) return null;
  const title = h('div', { class: 'h2 h2-mt-lg', text: t('cycleReport') });
  if (!cycle.rows.length) return [title, h('div', { class: 'empty-msg', text: t('cycleNoRows') })];
  const sum = cycle.summary;
  const mono = (text, cls = '') => h('td', { class: `mono ${cls}`.trim(), text });
  const over = ms => (ms === null || ms === undefined || ms === 0 ? '—' : plusTime(ms / 1000));
  const sums = sum.cycles ? [
    h('p', { class: 'lead', text: cycleTotalText(sum) }),
    h('div', { class: 'table-scroll' }, h('table', { class: 'cycle-sums' },
      h('thead', null, h('tr', null, ['cyclePart', 'cycleLateCount', 'cycleMedian', 'cycleMax', 'cycleSum'].map(key => h('th', { text: t(key) })))),
      h('tbody', null, sum.parts.map(p => h('tr', null,
        h('td', { text: t(PART_TEXT[p.part]) }),
        mono(t('cycleLateOf', { late: p.late, measured: p.measured })),
        mono(over(p.over_median_ms)), mono(over(p.over_max_ms)), mono(over(p.over_ms))))))),
    cycleReasonsText(sum) ? h('p', { class: 'lead', text: cycleReasonsText(sum) }) : null,
  ] : null;
  const rows = cycle.rows.map(r => cycleRow(cycle, r));
  return [title, h('p', { class: 'lead', text: t('cycleReportHelp') }), sums,
    h('div', { class: 'table-scroll' }, h('table', { class: 'cycle-rows' },
      h('thead', null, h('tr', null, h('th', { text: t('cycleMatches') }), h('th', { text: 'FIELD' }), h('th', { text: t('cycleTime') }), h('th', { text: t('cycleOverPlan') }),
        Object.values(PART_TEXT).map(key => h('th', { text: t(key) })))),
      h('tbody', null, rows.map(r => h('tr', null,
        h('td', null, h('b', { class: 'mono', text: `${r.from} → ${r.to}` }), h('small', { text: fmtClockHHMM(r.at) })),
        h('td', { text: r.field.replace(/^FIELD\s+/i, '') }),
        mono(fmtMMSS(r.total / 1000, false)), mono(r.over === null ? '—' : plusTime(r.over / 1000)),
        r.parts.map(p => h('td', { class: 'mono' + (p.over !== null ? ' late' : '') },
          p.spent === null ? t('paceNoData') : fmtMMSS(p.spent / 1000, false),
          p.over !== null ? h('small', { text: plusTime(p.over / 1000) }) : null,
          p.over !== null && p.reason ? h('small', { text: t(REASON_TEXT[p.reason]) }) : null)))))))];
}

function reportText(ev, m, cycle) {
  const lines = [t('eventReportTitle', { name: ev.name }), t('reportGenerated', { time: fmtClockHHMM(new Date().toISOString()) }), ''];
  lines.push('FIELDs');
  for (const f of m.fields) {
    const avg = f.metrics.cycle_avg_s ? fmtMMSS(Math.round(f.metrics.cycle_avg_s), false) : '—';
    lines.push(t('fieldReportLine', { field: f.name, count: f.played, last: f.last, average: avg }));
  }
  if (cycle?.summary?.cycles) {
    lines.push('', t('cycleReport').toUpperCase(), cycleTotalText(cycle.summary));
    for (const p of cycle.summary.parts) {
      const extra = p.late ? ` · ${t('cycleMedian')} ${plusTime(p.over_median_ms / 1000)} · ${t('cycleMax')} ${plusTime(p.over_max_ms / 1000)}` : '';
      lines.push(`- ${t(PART_TEXT[p.part])}: ${t('cycleLateCount')} ${t('cycleLateOf', { late: p.late, measured: p.measured })}${extra}`);
    }
    const reasons = cycleReasonsText(cycle.summary);
    if (reasons) lines.push(reasons);
  }
  lines.push('', `ISSUES (${m.issues.length})`);
  for (const i of m.issues) lines.push(`- ${fmtClockHHMM(i.at)} ${i.field} ${i.match} ${i.station} ${i.team} · ${i.cat} · ${i.text}${i.closed ? t('closedSuffix') : t('openSuffix')}`);
  lines.push('', t('countedScratchNotes', { count: m.notes.length }));
  for (const n of m.notes) lines.push(`- ${fmtClockHHMM(n.at)}${n.team ? ' ' + n.team : ''} · ${n.text}`);
  return lines.join('\n');
}

function renderFtaReport() {
  const r = state.report;
  let body;
  if (!r || r.loading) body = h('div', { class: 'empty-msg', text: t('loading') });
  else if (r.error) body = h('div', { class: 'empty-msg', text: st(r.error) });
  else {
    const m = reportModel(r.event);
    const text = reportText(r.event, m, r.cycle);
    const today = new Date().toISOString().slice(0, 10);
    body = [
      h('div', { class: 'report-acts' },
        h('button', { class: 'primary compact-flush', type: 'button', text: t('refresh'), onClick: loadReport }),
        h('button', { class: 'ghost', type: 'button', text: t('downloadText'),
          onClick: () => downloadFile(t('reportFilename', { date: today }), text, 'text/plain;charset=utf-8') }),
        r.cycle?.rows?.length ? h('button', { class: 'ghost', type: 'button', text: t('cycleCsv'),
          onClick: () => downloadFile(t('cycleFilename', { date: today }), '\ufeff' + cycleCsv(r.cycle), 'text/csv;charset=utf-8') }) : null,
        h('button', { class: 'ghost', type: 'button', text: t('print'), onClick: () => window.print() })
      ),
      h('p', { class: 'lead', text: t('reportHelp') }),
      h('div', { class: 'h2', text: 'FIELDs' }),
      h('div', { class: 'report-fields' }, m.fields.map(f => h('div', { class: 'report-card' },
        h('div', { class: 'n', text: f.name }),
        h('div', { class: 'k' }, h('b', { class: 'mono', text: String(f.played) }), t('matchesStarted')),
        h('div', { class: 'k' }, t('lastMatch'), h('b', { class: 'mono', text: f.last })),
        h('div', { class: 'k' }, t('averageCycle'), h('b', { class: 'mono', text: f.metrics.cycle_avg_s ? fmtMMSS(Math.round(f.metrics.cycle_avg_s), false) : '—' }))
      ))),
      renderCycleReport(r.cycle),
      h('div', { class: 'h2 h2-mt-lg', text: `ISSUES (${m.issues.length})` }),
      m.issues.length
        ? m.issues.map(i => h('div', { class: 'issue-li' + (i.closed ? ' closed' : '') },
            h('div', null,
              h('b', { text: `${i.team} · ${i.cat}` }),
              h('small', { text: `${fmtClockHHMM(i.at)} · ${i.field} · ${i.match} · ${i.station}${i.closed ? t('issueClosedSuffix') : t('issueOpenSuffix')}` }),
              i.text ? h('small', { text: i.text }) : null
            )
          ))
        : h('div', { class: 'empty-msg', text: t('noRecordedIssues') }),
      h('div', { class: 'h2 h2-mt-lg', text: t('countedScratchNotes', { count: m.notes.length }) }),
      m.notes.length
        ? m.notes.map(n => h('div', { class: 'nt' },
            h('div', { class: 'meta' }, h('span', { class: 'mono', text: fmtClockHHMM(n.at) }), n.team ? [' · ', h('span', { class: 'mono', text: n.team })] : null),
            n.text))
        : h('div', { class: 'empty-msg', text: t('noNotes') }),
    ];
  }
  return h('div', { class: 'fta-shell' },
    renderFtaTopBar(),
    h('div', { class: 'pad-col report' }, h('div', { class: 'h2', text: t('dayReport') }), body)
  );
}

// ---------- Instalar en inicio ----------
function isStandalone() {
  return window.matchMedia?.('(display-mode: standalone)').matches || window.navigator.standalone === true;
}

// ---------- Sound alert (FTA view only) ----------
// A short beep when a new ISSUE opens or a robot passes 2 min without arriving.
// Browsers only allow audio after a tap, so the context starts on the first touch.
let audioCtx = null;
document.addEventListener('pointerdown', () => {
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === 'suspended') audioCtx.resume();
  } catch { audioCtx = null; }
}, { capture: true });

function soundOn() {
  const defaultOn = !state.user?.simulated;
  try {
    const saved = localStorage.getItem('fta.sound');
    return saved === null ? defaultOn : saved !== 'off';
  } catch { return defaultOn; }
}

function beep() {
  if (!audioCtx || audioCtx.state !== 'running') return;
  const t = audioCtx.currentTime;
  [0, 0.18].forEach((offset, i) => {
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.frequency.value = i ? 660 : 880;
    gain.gain.setValueAtTime(0.0001, t + offset);
    gain.gain.exponentialRampToValueAtTime(0.25, t + offset + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + offset + 0.15);
    osc.connect(gain).connect(audioCtx.destination);
    osc.start(t + offset);
    osc.stop(t + offset + 0.16);
  });
}

function soundKeys(snap) {
  const keys = new Set();
  for (const f of snap?.fields || []) {
    for (const is of f.issues || []) {
      if (is.closed) continue;
      keys.add('issue:' + is.id);
      if (is.priority === 'HIGH') keys.add('high:' + is.id);
    }
    (f.current?.stations || []).forEach((st, i) => {
      if ((st.alerts || []).includes('NOT_ARRIVED_LONG')) keys.add(`late:${f.current.id}:${i}`);
    });
  }
  return keys;
}

function soundCheck() {
  if (state.user?.role !== 'FTA') return;
  const now = soundKeys(state.snap);
  const before = state.soundSeen;
  state.soundSeen = now;
  if (!before || !soundOn()) return; // first snapshot: what already exists is not news
  for (const k of now) {
    if (!before.has(k)) { beep(); state.soundFlash = Date.now(); return; }
  }
}

function soundButton() {
  const on = soundOn();
  return h('button', {
    class: 'linkbtn sound-btn' + (on ? ' on' : ''), type: 'button',
    text: on ? t('soundOn') : t('soundOff'),
    title: t('soundHelp'),
    onClick: () => {
      try { localStorage.setItem('fta.sound', on ? 'off' : 'on'); } catch { /* per-device */ }
      if (!on) beep();
      render();
    },
  });
}

function installButton() {
  if (isStandalone() || !state.key || state.user?.web_demo) return null;
  return h('button', { class: 'linkbtn install-btn', type: 'button', text: t('fullScreen'), onClick: () => {
    // The home-screen app on iPhone does not share Safari's storage: the shortcut must carry the key.
    history.replaceState(null, '', location.pathname + '#k=' + encodeURIComponent(state.key));
    state.installSheet = true;
    render();
  } });
}

function renderInstallSheet() {
  const close = () => {
    state.installSheet = false;
    history.replaceState(null, '', location.pathname);
    render();
  };
  return [
    h('div', { class: 'dim', onClick: close }),
    h('div', { class: 'sheet', role: 'dialog', 'aria-label': t('installOnHome') },
      h('div', { class: 'sheet-hd' },
        h('span', { class: 'h2', text: t('fullScreen') }),
        h('button', { class: 'ghost', type: 'button', text: t('done'), onClick: close })
      ),
      h('p', { class: 'lead', text: t('installHelp') }),
      h('p', { class: 'lead', text: t('installIphone') }),
      h('p', { class: 'lead', text: t('installAndroid') }),
      h('p', { class: 'cite', text: t('installKeyNotice') })
    ),
  ];
}

function renderFtaLog() {
  return h('div', { class: 'fta-shell' },
    renderFtaTopBar(),
    h('div', { class: 'setgrid' },
      renderIssuesAndTimelineColumn(),
      // One log column per FIELD after the first (the first sits under the issues).
      ...(state.snap?.fields || []).slice(1).map((f, i) =>
        h('div', null,
          h('div', { class: 'h2', text: t('fieldLog', { field: f.name || `FIELD ${i + 2}` }) }),
          ...[...(f.timeline || [])].reverse().map(row =>
            h('div', { class: 'tl' },
              h('span', { class: 'mono', text: fmtClockHHMM(row.at) }),
              h('span', { text: row.text })
            )
          )
        )
      )
    )
  );
}

function initChecklistDraft() {
  state.checklistDraft = {
    short: (state.snap?.checklists?.short || []).map(x => ({ ...x })),
    long: (state.snap?.checklists?.long || []).map(x => ({
      ...x,
      children: (x.children || []).map(c => ({ ...c })),
    })),
  };
}

function renderFtaAdmin() {
  if (!state.checklistDraft) initChecklistDraft();
  const cd = state.checklistDraft;
  const roles = [
    ['FTAA', 'FTAA'],
    ['HR', 'Head Referee'],
    ['FIELD_SUPERVISOR', 'Field Supervisor'],
    ['VIEWER', 'Monitor'],
  ];

  // QR box
  let qrBox = null;
  if (state.selectedQrUser) {
    const qu = state.selectedQrUser;
    const qrDiv = h('div', { class: 'qr' },
      qu.blobUrl ? h('img', { src: qu.blobUrl, alt: t('qrAlt', { name: qu.name }) }) : null
    );
    qrBox = h('div', { class: 'qrbox' },
      qrDiv,
      h('div', null,
        h('div', { class: 'qr-title', text: t('qrForPerson', { name: qu.name }) }),
        h('p', { class: 'lead lead-sm' },
          t('qrScanHelp'),
          h('span', { class: 'mono', text: location.origin }),
          t('qrRoleHelp', { role: roleLabel(qu.role) })
        )
      )
    );
  }

  return h('div', { class: 'fta-shell' },
    renderFtaTopBar(),
    h('div', { class: 'admin' },
      // Left: Personas y QR
      h('div', null,
        h('div', { class: 'h2', text: t('people') }),
        h('div', { class: 'admin-form' },
          h('input', {
            class: 'input flush', placeholder: t('optionalNamePlaceholder'), 'aria-label': t('optionalPersonName'),
            value: state.newUserName,
            onInput: e => { state.newUserName = e.target.value; },
          }),
          h('div', { class: 'seg' }, roles.map(([rId, rLbl]) =>
            h('button', {
              class: state.newUserRole === rId ? 'on' : '',
              type: 'button', text: rLbl,
              onClick: () => { state.newUserRole = rId; render(); },
            })
          )),
          state.newUserRole === 'FTAA' && (state.snap?.fields || []).length
            ? h('div', { class: 'seg', 'aria-label': t('ftaaFieldsLabel') },
                (state.snap?.fields || []).map(f => h('button', {
                  class: newFtaaFields().includes(f.id) ? 'on' : '', type: 'button', text: fieldAssignLabel(f, null),
                  onClick: () => {
                    const set = new Set(newFtaaFields());
                    if (set.has(f.id)) set.delete(f.id); else set.add(f.id);
                    state.newUserFields = [...set];
                    render();
                  },
                })))
            : null,
          h('button', {
            class: 'primary compact-flush', type: 'button', text: t('createQr'),
            onClick: async () => {
              // No name: the profile is named after its role ("Head Referee", "Head Referee 2"…).
              const taken = new Set(state.users.map(u => u.name));
              let name = state.newUserName.trim();
              if (!name) {
                const base = roleLabel(state.newUserRole);
                name = base;
                for (let n = 2; taken.has(name); n++) name = `${base} ${n}`;
              }
              state.newUserName = '';
              const fields = state.newUserRole === 'FTAA' ? newFtaaFields() : [];
              state.newUserFields = null;
              const res = await sendAction('user', { name, role: state.newUserRole });
              const id = res?.user?.id;
              for (const field of id ? fields : []) await sendAction('delegate', { field, actor: id });
            },
          })
        ),
        h('table', { class: 'utable' },
          h('tbody', null, state.users.map(u => {
            const mine = delegatedFields(u.id);
            const roleTxt = roleLabel(u.role) + (mine.length ? ` · ${mine.map(f => f.name).join(', ')}` : '');
            return h('tr', null,
              h('td', { text: u.name }),
              h('td', { class: 'role' },
                h('span', { text: roleTxt }),
                u.role === 'FTAA' && !mine.length ? h('span', { class: 'warn-text', text: ` · ${t('noFieldYet')}` }) : null,
                u.role === 'FTAA'
                  ? h('div', { class: 'seg field-assign', 'aria-label': t('ftaaFieldsLabel') },
                      (state.snap?.fields || []).map(f => {
                        const on = f.delegate?.id === u.id;
                        return h('button', {
                          class: on ? 'on' : '', type: 'button', text: fieldAssignLabel(f, u.id),
                          onClick: () => sendAction('delegate', { field: f.id, actor: on ? null : u.id }),
                        });
                      }))
                  : null),
              h('td', { class: 'acts-td' },
                h('button', { type: 'button', text: 'QR', onClick: () => loadQrForUser(u.id) }),
                state.confirmRevokeId === u.id
                  ? [
                      h('button', {
                        class: 'revoke-confirm', type: 'button', text: t('confirmRevoke'),
                        onClick: async () => {
                          state.confirmRevokeId = null;
                          await sendAction('revoke', { actor: u.id }, { global: true });
                        },
                      }),
                      h('button', {
                        type: 'button', text: 'No',
                        onClick: () => { state.confirmRevokeId = null; render(); },
                      }),
                    ]
                  : h('button', {
                      type: 'button', text: t('revoke'),
                      onClick: () => { state.confirmRevokeId = u.id; render(); },
                    })
              )
            );
          }))
        ),
        qrBox
      ),
      // Right: Checklists
      h('div', null,
        h('div', { class: 'h2', text: t('shortChecklistTitle') }),
        cd.short.map((it, idx) =>
          h('div', { class: 'edit-row simple' },
            h('span', { class: 'h', text: '⋮⋮' }),
            h('input', {
              class: 'input h54', value: it.label, 'aria-label': t('shortItem', { number: idx + 1 }),
              onInput: e => { it.label = e.target.value; },
            }),
            h('button', {
              type: 'button', 'aria-label': t('deleteItem'), text: '✕',
              onClick: () => { if (cd.short.length > 1) { cd.short.splice(idx, 1); render(); } },
            })
          )
        ),
        h('button', {
          class: 'ghost sm add-btn', type: 'button', text: t('addItem'),
          onClick: () => {
            cd.short.push({ id: 'item_' + (cd.short.length + 1), label: '', detail: null, ref: null });
            render();
          },
        }),
        h('div', { class: 'h2 h2-mt-lg', text: t('longChecklistTitle') }),
        cd.long.map((it, idx) => {
          const chCount = (it.children || []).length;
          const isOpen = !!state.expandedEditLong[it.id || idx];
          return h('div', null,
            h('div', { class: 'edit-row' },
              h('span', { class: 'h', text: '⋮⋮' }),
              h('input', {
                class: 'input h54', value: it.label, 'aria-label': t('longItem', { number: idx + 1 }),
                onInput: e => { it.label = e.target.value; },
              }),
              h('button', {
                type: 'button',
                text: chCount ? `${isOpen ? '▾' : '▸'} ${chCount} sub` : '+ sub',
                onClick: () => {
                  state.expandedEditLong[it.id || idx] = !isOpen;
                  render();
                },
              }),
              h('button', {
                type: 'button', 'aria-label': t('deleteLongItem'), text: '✕',
                onClick: () => { if (cd.long.length > 1) { cd.long.splice(idx, 1); render(); } },
              })
            ),
            isOpen
              ? h('div', { class: 'sub-edit' },
                  (it.children || []).map((ch, cIdx) =>
                    h('div', { class: 'sub-edit-row' },
                      h('input', {
                        class: 'input flush', value: ch.label, 'aria-label': t('subItem', { number: cIdx + 1 }),
                        onInput: e => { ch.label = e.target.value; },
                      }),
                      h('button', {
                        type: 'button', 'aria-label': t('deleteSubItem'), text: '✕',
                        onClick: () => { it.children.splice(cIdx, 1); render(); },
                      })
                    )
                  ),
                  h('button', {
                    class: 'ghost sm', type: 'button', text: t('addSubItem'),
                    onClick: () => {
                      it.children = it.children || [];
                      it.children.push({ id: 'sub_' + (it.children.length + 1), label: '', detail: null, ref: null });
                      render();
                    },
                  })
                )
              : null
          );
        }),
        h('button', {
          class: 'primary compact', type: 'button', text: t('saveChecklists'),
          onClick: () => sendAction('checklist_template', {
            short: cd.short.filter(x => x.label.trim()),
            long: cd.long.filter(x => x.label.trim()),
          }),
        })
      )
    )
  );
}

// ---------- SHEETS & MODALS ----------
function renderOfflineBar() {
  const age = Math.max(1, Math.floor((Date.now() - state.lastGoodPollAt) / 1000));
  return h('div', { class: 'offline-bar', text: t('offlineAge', { seconds: age }) });
}

function renderSheetsAndModals() {
  const nodes = [];
  if (state.newVersion) {
    nodes.push(h('div', { class: 'update-bar', role: 'status' },
      h('span', { text: t('newVersion') }),
      state.user?.role === 'VIEWER' ? null
        : h('button', { class: 'primary', type: 'button', text: t('reloadNow'), onClick: () => location.reload() })
    ));
  }
  if (state.installSheet) nodes.push(...renderInstallSheet());

  // 1. + Detalles sheet (mockup 8)
  if (state.detailSheet) {
    const ds = state.detailSheet;
    const label = ds.labelKey ? t(ds.labelKey) : st(ds.label);
    const close = () => { state.detailSheet = null; render(); };
    const isHubs = ds.itemId === 'hubs';

    const body = isHubs
      ? [
          h('p', { class: 'lead', text: t('hubLedHelp') }),
          h('div', { class: 'led-ok' },
            h('span', { class: 'led' }, h('i', { class: 'g' }), h('i', { class: 'g' }), h('i', { class: 'g' }), h('i', { class: 'b' }), h('i', { class: 'b' }), h('i', { class: 'g' })),
            h('div', null, h('b', { text: t('hubLedGreen') }), h('br'), t('hubLedAddress'))
          ),
          h('div', { class: 'sec', text: t('hubLedNotReady') }),
          h('div', { class: 'led-bad' },
            h('span', { class: 'led' }, h('i', { class: 'b' }), h('i', { class: 'b' }), h('i', { class: 'b' }), h('i', { class: 'b' }), h('i', { class: 'b' }), h('i', { class: 'b' })),
            h('div', null, h('b', { text: t('hubLedSolidBlue') }), t('hubLedSolidBlueHelp'))
          ),
          h('div', { class: 'led-bad' },
            h('span', { class: 'led' }, h('i', { class: 'b' }), h('i', { class: 'o0' }), h('i', { class: 'b' }), h('i', { class: 'o0' }), h('i', { class: 'b' }), h('i', { class: 'o0' })),
            h('div', null, h('b', { text: t('hubLedBlinkingBlue') }), t('hubLedBlinkingBlueHelp'))
          ),
          h('div', { class: 'led-bad' },
            h('span', { class: 'led' }, h('i', { class: 'o' }), h('i', { class: 'o0' }), h('i', { class: 'o' }), h('i', { class: 'o0' }), h('i', { class: 'o' }), h('i', { class: 'o0' })),
            h('div', null, h('b', { text: t('hubLedBlinkingOrange') }), t('hubLedBlinkingOrangeHelp'))
          ),
          h('p', { class: 'cite' },
            t('hubLedNaHelp'),
            h('br'),
            t('sourceLabel') + (st(ds.ref) || t('hubLedSource'))
          ),
        ]
      : [
          h('p', { class: 'lead', text: st(ds.detail) || t(ds.detailKey) }),
          ds.ref ? h('p', { class: 'cite', text: t('sourceReference', { source: st(ds.ref) }) }) : null,
        ];

    const applyState = async newState => {
      close();
      if (ds.kind === 'short') {
        await sendAction('check_item', { field: ds.fieldId, attempt: ds.attemptId, station: ds.stationIdx, item: ds.itemId, state: newState });
      } else if (ds.kind === 'reset') {
        await sendAction('field_reset', { field: ds.fieldId, attempt: ds.attemptId, state: newState });
      } else if (ds.kind === 'long') {
        await sendAction('session_check', { field: ds.fieldId, item: ds.itemId, state: newState });
      }
    };

    nodes.push(
      h('div', { class: 'dim', onClick: close }),
      h('div', { class: 'sheet', role: 'dialog', 'aria-label': label },
        h('div', { class: 'sheet-hd' },
          h('span', { class: 'h2', text: label }),
          h('button', { class: 'ghost', type: 'button', text: t('close'), onClick: close })
        ),
        body,
        h('div', { class: 'two big' },
          h('button', { class: 'yes okc', type: 'button', text: isHubs ? t('markGreen') : t('markOk'), onClick: () => applyState('OK') }),
          h('button', { class: 'no', type: 'button', text: 'N/A', onClick: () => applyState('NA') })
        )
      )
    );
  }

  // 2. Reportar ISSUE sheet (mockup 9)
  if (state.issueSheet) {
    const is = state.issueSheet;
    const close = () => { state.issueSheet = null; render(); };
    const fields = state.snap?.fields || [];

    nodes.push(
      h('div', { class: 'dim', onClick: close }),
      h('div', { class: 'sheet', role: 'dialog', 'aria-label': t('reportIssue') },
        h('div', { class: 'sheet-hd' },
          h('span', { class: 'h2', text: is.teamReport ? t('reportRobot') : is.fieldDamageOnly ? (is.lockField ? t('fieldProblemAt', { station: is.stationLabel }) : t('fieldProblem')) : t('reportIssue') }),
          h('button', { class: 'ghost', type: 'button', text: t('cancel'), onClick: close })
        ),
        is.teamReport ? renderTeamPicker(is) : null,
        h('p', { class: 'lead', text: is.teamReport
          ? t('reportRobotHelp')
          : is.fieldDamageOnly
          ? t('reportFieldHelp')
          : t('reportIssueHelp') }),
        is.fieldDamageOnly && is.lockField
          ? null
          : is.fieldDamageOnly
          ? h('div', { class: 'flag-row' }, fields.map(fld =>
              h('button', {
                class: 'ghost sm' + (is.fieldId === fld.id ? ' on' : ''), type: 'button', text: fld.name,
                onClick: () => { is.fieldId = fld.id; is.attemptId = fld.current?.id; render(); },
              })
            ))
          : h('div', { class: 'itypes' }, ISSUE_CATEGORIES.filter(c => !is.teamReport || c.id !== 'FIELD_DAMAGE').map(c =>
              h('button', {
                class: 'itype' + (is.category === c.id ? ' on' : ''), type: 'button',
                onClick: () => { is.category = c.id; render(); },
              }, h('b', { text: t(c.label) }), h('span', { text: t(c.desc) }))
            )),
        is.fieldDamageOnly
          ? h('div', { class: 'fp-picks' }, FIELD_PROBLEMS.map(key => {
              const label = t(key);
              const on = is.text.split(' · ').includes(label);
              return h('button', {
                class: 'chip-btn' + (on ? ' on' : ''), type: 'button', text: label,
                onClick: () => {
                  const parts = is.text.split(' · ').map(x => x.trim()).filter(Boolean);
                  is.text = (on ? parts.filter(x => x !== label) : [...parts, label]).join(' · ');
                  render();
                },
              });
            }))
          : null,
        is.fieldDamageOnly
          ? h('div', null,
              h('div', { class: 'field-l mt', text: t('optionalPriority') }),
              prioritySeg(is.priority || null, pr => { is.priority = pr; render(); }))
          : null,
        h('div', { class: 'photo-pick' },
          // Reinspection: a photo is recommended, never required (FTA request, 28-nov).
          photoButton(files => { is.files = [...(is.files || []), ...files]; render(); }, t('addPhotoIcon'),
            !is.fieldDamageOnly && is.category === 'REINSPECTION' && !is.files?.length ? 'ghost photo-suggest' : 'ghost'),
          is.files?.length
            ? h('span', { text: is.files.length === 1 ? t('onePhotoReady') : t('photosReady', { count: is.files.length }) })
            : !is.fieldDamageOnly && is.category === 'REINSPECTION'
              ? h('span', { class: 'photo-hint', text: t('reinspectionPhotoHelp') })
              : null
        ),
        h('textarea', {
          class: 'ta mt', placeholder: is.fieldDamageOnly ? t('fieldProblemPlaceholder') : t('issuePlaceholder'), 'aria-label': t('issueDescription'),
          value: is.text,
          onInput: e => { is.text = e.target.value; },
        }),
        h('button', {
          class: 'primary', type: 'button',
          text: is.fieldDamageOnly ? t('reportFieldProblem') : t('reportIssueCategory', { category: categoryLabel(is.category) }),
          onClick: async () => {
            const txt = is.text.trim() || (CATEGORY_KEYS[is.category] ? t(CATEGORY_KEYS[is.category], {}, 'es') : t('issueReported', {}, 'es'));
            if (is.teamReport) {
              const team = String(is.team || '').trim();
              const known = state.snap?.teams || [];
              if (known.length ? !known.includes(team) : !/^\d{1,6}$/.test(team)) {
                showToast(known.length ? t('selectListedTeam') : t('enterTeamNumber'), 'err', 3000);
                return;
              }
              const files = is.files || [];
              close();
              const res = await sendAction('team_issue', { team, category: is.category, text: txt });
              if (!res?.issue) return;
              if (files.length) await attachPhotos(res.field, res.issue, files);
              const fld = (state.snap?.fields || []).find(x => x.id === res.field);
              showToast(fld ? t('issueAtField', { team, field: fld.name }) : t('issueInPits', { team }), 'ok', 3500);
              return;
            }
            const payload = {
              field: is.fieldId,
              attempt: is.attemptId,
              station: is.fieldDamageOnly ? null : is.stationIdx,
              category: is.fieldDamageOnly ? 'FIELD_DAMAGE' : is.category,
              text: txt,
              priority: is.fieldDamageOnly ? (is.priority || null) : undefined,
            };
            const files = is.files || [];
            close();
            const res = await sendAction('station_issue', payload);
            if (res?.issue && files.length) await attachPhotos(payload.field, res.issue, files);
          },
        })
      )
    );
  }

  // 3. Nota para el FTA sheet
  if (state.noteSheet) {
    const ns = state.noteSheet;
    const close = () => { state.noteSheet = null; render(); };
    nodes.push(
      h('div', { class: 'dim', onClick: close }),
      h('div', { class: 'sheet', role: 'dialog', 'aria-label': t('noteToFta') },
        h('div', { class: 'sheet-hd' },
          h('span', { class: 'h2', text: t('noteToFtaTeam', { team: ns.team || '' }) }),
          h('button', { class: 'ghost', type: 'button', text: t('cancel'), onClick: close })
        ),
        h('textarea', {
          class: 'ta mt', placeholder: t('teamNotePlaceholder'), 'aria-label': t('noteToFta'),
          value: ns.text,
          onInput: e => { ns.text = e.target.value; },
        }),
        h('button', {
          class: 'primary', type: 'button', text: t('saveNote'),
          onClick: async () => {
            if (!ns.text.trim()) return;
            const payload = { text: ns.text.trim(), team: ns.team || null };
            close();
            await sendAction('scratch', payload);
          },
        })
      )
    );
  }

  // 4. Handoff confirm modal (mockup 15)
  if (state.confirmModal) {
    const cm = state.confirmModal;
    const close = () => { state.confirmModal = null; render(); };
    const startStr = cm.startedAt ? t('startedAt', { time: fmtClockHHMM(cm.startedAt) }) : '';
    nodes.push(
      h('div', { class: 'modal-backdrop' },
        h('div', { class: 'modal', role: 'alertdialog', 'aria-label': t('fieldStillPlaying', { field: cm.otherName || t('otherField') }) },
          h('h3', { text: t('fieldStillPlaying', { field: cm.otherName || t('otherField') }) }),
          h('p', { text: t('handoffOverlapHelp', { match: cm.otherLabel || t('aMatch'), start: startStr, field: cm.targetName || t('thisField') }) }),
          h('div', { class: 'acts' },
            h('button', { class: 'cancel', type: 'button', text: t('waitForMatch'), onClick: close }),
            h('button', {
              class: 'force', type: 'button', text: t('forceHandoff'),
              onClick: async () => {
                const payload = { field: cm.fieldId, action: 'HANDOFF', attempt: cm.attemptId, confirm: true };
                close();
                await sendAction('ownership', payload);
              },
            })
          )
        )
      )
    );
  }

  // 5. Corregir MATCH modal
  if (state.photoView) {
    const closeView = () => { state.photoView = null; render(); };
    nodes.push(h('div', { class: 'photo-view', role: 'dialog', 'aria-label': t('photo'), onClick: closeView },
      h('img', { src: state.photoView, alt: t('issuePhoto') }),
      h('button', { class: 'ghost', type: 'button', text: t('close'), onClick: closeView })));
  }

  if (state.teamSwapModal) {
    const ts = state.teamSwapModal;
    const close = () => { state.teamSwapModal = null; render(); };
    const valid = /^\d{1,6}$/.test(ts.team.trim());
    nodes.push(
      h('div', { class: 'modal-backdrop' },
        h('div', { class: 'modal neutral', role: 'dialog', 'aria-label': t('swapTeam') },
          h('h3', { text: t('swapTeamAtStation', { station: ts.station }) }),
          h('p', { text: t('swapPracticeHelp', { team: ts.teams[ts.stationIdx] || '—' }) }),
          h('input', {
            class: 'input mono h54', value: ts.team, placeholder: t('teamNumber'), inputmode: 'numeric',
            'aria-label': t('newTeamNumber'), autocomplete: 'off',
            onInput: e => { ts.team = e.target.value; render(); },
          }),
          h('div', { class: 'acts' },
            h('button', { class: 'cancel', type: 'button', text: t('cancel'), onClick: close }),
            h('button', {
              class: 'primary compact-flush', type: 'button', text: t('change'), disabled: !valid,
              onClick: async () => {
                const teams = ts.teams.slice();
                teams[ts.stationIdx] = ts.team.trim();
                close();
                await sendAction('attempt_edit', { field: ts.fieldId, attempt: ts.attemptId, teams });
              },
            })
          )
        )
      )
    );
  }

  if (state.editMatchModal) {
    const em = state.editMatchModal;
    const close = () => { state.editMatchModal = null; render(); };
    nodes.push(
      h('div', { class: 'modal-backdrop' },
        h('div', { class: 'modal neutral', role: 'dialog', 'aria-label': t('editMatch') },
          h('h3', { text: t('editCurrentMatch') }),
          h('div', { class: 'field-l', text: t('matchLabel') }),
          h('input', {
            class: 'input mono h54', value: em.label, 'aria-label': t('matchLabel'),
            onInput: e => { em.label = e.target.value; },
          }),
          h('div', { class: 'modal-grid' }, STATION_NAMES.map((stName, idx) =>
            h('div', null,
              h('div', { class: 'field-l', text: stName }),
              h('input', {
                class: 'input mono h54', value: em.teams[idx] || '', placeholder: t('noTeam'),
                'aria-label': t('teamAtStation', { station: stName }),
                onInput: e => { em.teams[idx] = e.target.value; },
              })
            )
          )),
          h('div', { class: 'acts' },
            h('button', { class: 'cancel', type: 'button', text: t('cancel'), onClick: close }),
            h('button', {
              class: 'primary compact-flush', type: 'button', text: t('saveChanges'),
              onClick: async () => {
                const payload = {
                  field: em.fieldId, attempt: em.attemptId,
                  label: em.label.trim(),
                  teams: em.teams.map(t => t.trim() || null),
                };
                close();
                await sendAction('attempt_edit', payload);
              },
            })
          )
        )
      )
    );
  }

  mount(modalRoot, ...nodes);
}

// ---------- Main Render ----------
function render() {
  if (!state.user || !state.snap) {
    if (state.user && !state.snap) {
      mount(appEl, h('div', { class: 'pad', text: t('loadingEvent') }));
    } else {
      mount(appEl, renderLogin());
    }
    renderSheetsAndModals();
    return;
  }

  const path = location.pathname;
  let view;
  if (path.startsWith('/monitor/')) {
    view = renderMonitor();
  } else if (path === '/monitor') {
    view = state.user.role === 'HR' ? renderHrPhone() : renderMonitor();
  } else if (path === '/t') {
    view = renderTablet();
  } else if (path === '/fs') {
    view = renderFieldSupervisor();
  } else {
    // Default `/`
    if (state.user.role === 'FTA') {
      if (state.ftaTab === 'settings') view = renderFtaSettings();
      else if (state.ftaTab === 'log') view = renderFtaLog();
      else if (state.ftaTab === 'report') view = renderFtaReport();
      else if (state.ftaTab === 'users' || state.ftaTab === 'checklists') view = renderFtaAdmin();
      else view = renderFtaMain();
    } else if (state.user.role === 'FTAA') {
      view = renderTablet();
    } else if (state.user.role === 'FIELD_SUPERVISOR') {
      view = renderFieldSupervisor();
    } else if (state.user.role === 'HR') {
      view = renderHrPhone();
    } else {
      view = renderMonitor();
    }
  }

  if (state.user.simulated && !view.querySelector('.demo')) {
    const bar = view.querySelector('.app-bar') || view;
    bar.prepend(h('span', { class: 'demo', text: 'DEMO' }));
  }
  mount(appEl, view);
  renderSheetsAndModals();
}

// ---------- Boot ----------
function boot() {
  // Read #k= from QR login URL, persist, then clean URL fragment
  const hash = location.hash || '';
  const m = hash.match(/k=([a-zA-Z0-9_-]+)/);
  if (m) {
    const qrKey = m[1];
    writeStorage('fta.key', qrKey);
    history.replaceState(null, '', location.pathname + location.search);
    authenticate(qrKey, true);
    return;
  }
  if (state.key) {
    authenticate(state.key, false);
  } else {
    render();
  }
}

window.addEventListener('popstate', render);
boot();
