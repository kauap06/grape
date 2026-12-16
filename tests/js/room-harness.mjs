// Carrega room.js num DOM mÃ­nimo falso e devolve suas funÃ§Ãµes internas para
// teste. Nada de rede: os pontos de contato sÃ£o stubs registrados aqui.
import fs from 'node:fs';
import path from 'node:path';

const HYDRATED = new WeakSet();
let pendingFetches = 0;

function makeClassList() {
  const set = new Set();
  return {
    add: (...names) => names.forEach(n => set.add(n)),
    remove: (...names) => names.forEach(n => set.delete(n)),
    contains: n => set.has(n),
    toggle: (n, force) => {
      const on = force === undefined ? !set.has(n) : force;
      if (on) set.add(n); else set.delete(n);
      return on;
    },
    get value() { return Array.from(set).join(' '); }
  };
}

function ensure(node) {
  return hydrate(node);
}

function hydrate(node) {
  if (HYDRATED.has(node)) return node;
  HYDRATED.add(node);
  const impl = {
    _text: '',
    _value: '',
    _innerHTML: '',
    tagName: 'DIV',
    id: '',
    className: '',
    hidden: false,
    disabled: false,
    dataset: {},
    style: {},
    classList: makeClassList(),
    children: [],
    _attrs: {},
    _listeners: {},
    offsetWidth: 0,
    offsetHeight: 0,
    offsetLeft: 0,
    offsetTop: 0,
    clientWidth: 0,
    clientHeight: 0,
    scrollWidth: 0,
    scrollHeight: 0,
    textContent: '',
    srcObject: null,
    paused: true,
    readyState: 0,
    muted: false,
    src: '',
    autoplay: false,
    playsinline: false,
    isConnected: true,
    scrollTop: 0,
    _rect: { x: 0, y: 0, width: 100, height: 100, top: 0, left: 0, right: 100, bottom: 100 }
  };
  Object.defineProperty(node, '_ensure', { value: () => ensure(node), enumerable: false });
  for (const [key, value] of Object.entries(impl)) {
    if (!(key in node)) node[key] = value;
  }
  node._attrs ||= {};
  node._listeners ||= {};
  node.classList ||= makeClassList();
  node.style ||= {};
  node.dataset ||= {};
  node.children ||= [];
  node.appendChild ||= c => node.children.push(c);
  node.removeChild ||= c => { node.children = node.children.filter(x => x !== c); };
  node.insertBefore ||= c => node.children.push(c);
  node.replaceChildren ||= (...cs) => { node.children = cs; };
  node.setAttribute ||= (k, v) => { node._attrs[k] = v; };
  node.getAttribute ||= (k, v) => (node._attrs[k] === undefined ? v : node._attrs[k]);
  node.removeAttribute ||= k => { delete node._attrs[k]; };
  node.hasAttribute ||= k => node._attrs[k] !== undefined;
  node.toggleAttribute ||= (k, v) => { if (v) node._attrs[k] = ''; else delete node._attrs[k]; };
  node.addEventListener ||= (t, cb) => { (node._listeners[t] ||= []).push(cb); };
  node.removeEventListener ||= (t, cb) => { node._listeners[t] = (node._listeners[t] || []).filter(x => x !== cb); };
  node.dispatchEvent ||= ev => { (node._listeners[ev.type] || []).forEach(cb => cb(ev)); return true; };
  node.focus ||= () => {};
  node.blur ||= () => {};
  node.click ||= () => node.dispatchEvent(new MockEvent('click'));
  node.scrollIntoView ||= () => {};
  node.getBoundingClientRect ||= () => node._rect;
  node.querySelectorAll ||= () => [];
  node.querySelector ||= () => null;
  node.closest ||= () => null;
  node.matches ||= () => false;
  node.contains ||= () => false;
  node.pause ||= () => {};
  node.play ||= () => Promise.resolve();
  node.load ||= () => {};
  node.stop ||= () => {};
  node.insertAdjacentHTML ||= () => {};
  node.insertAdjacentElement ||= (p, c) => node.children.push(c);
  node.remove ||= () => {};
  node.replaceWith ||= () => {};
  node.cloneNode ||= () => ensure(templateDoc.createElement('div'));
  if (node.tagName === 'CANVAS') {
    node.getContext ||= () => ensure({ canvas: node, fillRect() {}, clearRect() {}, drawImage() {}, save() {}, restore() {}, translate() {}, scale() {}, rotate() {}, beginPath() {}, closePath() {}, fill() {}, stroke() {}, moveTo() {}, lineTo() {}, arc() {}, createImageData: () => ({ data: [] }), getImageData: () => ({ data: [] }), putImageData() {}, setTransform() {}, measureText: () => ({ width: 0 }), fillText() {}, strokeText() {}, globalAlpha: 1, globalCompositeOperation: 'source-over', imageSmoothingEnabled: true });
  }
  if (node.tagName === 'INPUT' || node.tagName === 'TEXTAREA' || node.tagName === 'SELECT') {
    node.select ||= () => {};
    node.setSelectionRange ||= () => {};
    node.reportValidity ||= () => true;
    node.checkValidity ||= () => true;
    node.options ||= [];
  }
  return node;
}

function createEl(mock, tag, id, attach) {
  const el = mock.createElement(tag);
  if (id) el.id = id;
  if (attach) {
    mock._pools.set(id, el);
    mock.storeById(id, el);
  }
  return ensure(el);
}

function cloneTemplate(tpl) {
  const copy = ensure({ tagName: tpl.tagName, id: tpl.id, className: tpl.className, dataset: { ...tpl.dataset }, _attrs: { ...tpl._attrs } });
  return copy;
}

const NODE_IDS = [
  'tab-people', 'tab-chat', 'panel-people', 'panel-chat', 'people-count', 'chat-count',
  'view-tabs', 'view-tab-grid', 'view-tab-camera', 'view-tab-screen', 'view-tab-multi',
  'stage', 'pane-camera', 'pane-screen', 'video-camera', 'video-screen', 'empty-camera', 'empty-screen',
  'toast-container', 'modal', 'modal-title', 'modal-body', 'modal-confirm', 'modal-cancel', 'modal-close',
  'toggle-mic-btn', 'toggle-camera-btn', 'toggle-screen-btn', 'switch-screen-btn', 'dock-mic',
  'dock-camera-device', 'dock-mic-device', 'dock-deafen', 'dock-leave', 'dock-fullscreen',
  'fullscreen-btn', 'multi-btn', 'multi-add-btn', 'multi-add-wrap', 'grid-view',
  'settings-btn', 'settings-modal', 'settings-tabs', 'settings-tab-profile', 'settings-tab-devices',
  'settings-tab-stream', 'settings-tab-room', 'settings-panel-profile', 'settings-panel-devices',
  'settings-panel-stream', 'settings-panel-room', 'settings-close',
  'devices-camera', 'devices-mic', 'devices-speaker', 'video-quality', 'frame-rate', 'mirror-self',
  'participants-list', 'members-tab', 'chat-tab', 'chat-list', 'chat-input', 'chat-send',
  'room-name', 'room-code', 'copy-code-btn', 'timer', 'mute-notifications-btn',
  'ctl-mic', 'ctl-camera', 'ctl-screen', 'ctl-deafen', 'ctl-leave',
  'stop-stream-modal', 'confirm-stop-stream', 'cancel-stop-stream',
  'leave-modal', 'confirm-leave', 'cancel-leave', 'kick-modal', 'confirm-kick', 'cancel-kick',
  'connection-status', 'reconnect-btn', 'avatar-self', 'self-name',
  'multi-participants', 'multi-focus',
  'pane-empty-camera', 'pane-empty-screen', 'pane-poster-camera', 'pane-poster-screen',
  'camera-pane-label', 'screen-pane-label', 'split-toggle'
];

const TEMPLATE_IDS = ['participant-row', 'grid-participant', 'chat-message', 'multi-tile'];

function makeDoc(url) {
  const mock = {
    location: { href: url, origin: 'https://127.0.0.1:8443', host: '127.0.0.1:8443', pathname: '/room.php', search: '', hash: '#name=Teste', reload() {} },
    _pools: new Map(),
    _els: new Map(),
    storeById(id, el) { this._els.set(id, el); },
    createElement(tag) {
      const el = hydrate({
        tagName: tag.toUpperCase(),
        _children: [],
        _attrs: {},
        _listeners: {},
        classList: makeClassList(),
        dataset: {},
        style: {},
        textContent: '',
        value: '',
        innerHTML: ''
      });
      decorate(el, this);
      return el;
    },
    getElementById(id) {
      if (!this._els.has(id)) {
        const pool = this._pools.get(id);
        const el = pool ? cloneTemplate(pool) : this.createElement(id.includes('modal') ? 'div' : id.startsWith('tab-') ? 'button' : 'div');
        el.id = id;
        decorate(el, this);
        this._els.set(id, el);
      }
      return this._els.get(id);
    },
    querySelector(sel) {
      const m = String(sel).match(/^#([A-Za-z0-9_-]+)$/);
      if (m) return this.getElementById(m[1]);
      const m2 = String(sel).match(/^\[data-([a-z-]+)="([^"]+)"\]$/);
      if (m2) return null;
      return null;
    },
    querySelectorAll() { return []; },
    getElementsByClassName() { return []; },
    getElementsByTagName() { return []; },
    get body() { return this.getElementById('body'); },
    get head() { return this.getElementById('head'); },
    documentElement: ensure({ tagName: 'HTML', classList: makeClassList(), _attrs: {}, _listeners: {}, dataset: {}, style: {}, children: [] }),
    title: 'Teste - Grape',
    readyState: 'complete',
    addEventListener(t, cb) { (this._listeners ||= {})[t] ||= []; this._listeners[t].push(cb); },
    removeEventListener(t, cb) { this._listeners[t] = (this._listeners[t] || []).filter(x => x !== cb); },
    dispatchEvent(ev) { (this._listeners?.[ev.type] || []).forEach(cb => cb(ev)); return true; },
    _listeners: {},
    createDocumentFragment() { return this.createElement('fragment'); },
    createTextNode(text) { const n = this.createElement('span'); n.textContent = text; return n; },
    hasFocus() { return true; },
    activeElement: null,
    cookie: '',
    visibilityState: 'visible',
    hidden: false
  };
  mock.storeById('body', createEl(mock, 'body', 'body', false));
  mock.storeById('head', createEl(mock, 'head', 'head', false));
  return mock;
}

function decorate(el, doc) {
  el.querySelector ||= sel => {
    const m = String(sel).match(/^#([A-Za-z0-9_-]+)$/);
    if (m) return doc.getElementById(m[1]);
    return null;
  };
  el.querySelectorAll ||= () => [];
  el.closest ||= () => null;
  return el;
}

export async function loadRoom({ url = 'https://127.0.0.1:8443/room.php?code=ABCD#name=Teste&home=https%3A%2F%2F127.0.0.1%3A8443%2F',
  stateOverrides = {}, fakeStream = null, fetchImpl = null } = {}) {
  const doc = makeDoc(url);
  const rafQueue = [];

  const g = globalThis;
  const define = (key, value) => Object.defineProperty(g, key, { value, configurable: true, writable: true, enumerable: true });
  g.window = g;
  g.document = doc;
  g.self = g;
  define('navigator', { mediaDevices: { getDisplayMedia: async () => fakeStream, getUserMedia: async () => ({ getTracks: () => [] }), enumerateDevices: async () => [] }, userAgent: 'node-harness', language: 'pt-BR' });
  define('location', doc.location);
  define('requestAnimationFrame', cb => { rafQueue.push(cb); return rafQueue.length; });
  define('cancelAnimationFrame', () => {});
  define('getComputedStyle', () => ({ getPropertyValue: () => '' }));
  define('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  define('localStorage', storage());
  define('sessionStorage', storage());
  define('indexedDB', { open: () => ({ addEventListener() {}, onerror: null, onsuccess: null }) });
  define('fetch', fetchImpl || (async () => ({ ok: true, status: 200, json: async () => ({ success: true, rooms: [] }), text: async () => '{}' })));
  define('MediaStream', class { constructor(tracks = []) { this._t = tracks; } getTracks() { return this._t; } getVideoTracks() { return this._t.filter(t => t.kind === 'video'); } getAudioTracks() { return this._t.filter(t => t.kind === 'audio'); } });
  define('HTMLMediaElement', class {});
  define('AudioContext', class { constructor() { this.state = 'suspended'; this.destination = {}; } createMediaStreamSource() { return { connect() {} }; } createAnalyser() { return { fftSize: 512, frequencyBinCount: 256, getByteFrequencyData() {}, connect() {}, disconnect() {} }; } resume() { return Promise.resolve(); } close() { return Promise.resolve(); } });
  define('MediaStreamTrackProcessor', class {});
  define('screen', { width: 1920, height: 1080, orientation: { type: 'landscape-primary', addEventListener() {} } });
  define('innerWidth', 1366);
  define('innerHeight', 768);
  define('devicePixelRatio', 1);
  define('WebSocket', class { constructor() { this.readyState = 0; this.handlers = {}; } addEventListener(t, cb) { (this.handlers[t] ||= []).push(cb); } send() {} close() {} });
  define('requestIdleCallback', cb => cb({ timeRemaining: () => 5 }));
  define('cancelIdleCallback', () => {});
  define('isSecureContext', true);
  define('Notification', class { static permission = 'denied'; });
  define('CSS', { supports: () => false });
  define('Image', class { constructor() { this.onload = null; this.onerror = null; this.width = 0; this.height = 0; } set src(v) {} });
  define('APP_CONFIG', { baseUrl: '', wsUrl: 'wss://127.0.0.1:8443/ws', csrfToken: 'harness', preferences: {}, debug: false, room: { id: 1, inviteCode: 'ABCD', name: 'Teste', maxParticipants: 8, ...(stateOverrides.roomConfig || {}) } });
  const utilsStub = `
    export class Logger { static log(){} static info(){} static warn(){} static error(){} static debug(){} }
    export class Toast { static info(){} static success(){} static error(){} static warn(){} }
    export class Modal { static open(){} static close(){} }
    export const Storage = {
      get(k, d) { const v = globalThis.__store.get(k); return v === undefined ? d : JSON.parse(v); },
      set(k, v) { globalThis.__store.set(k, JSON.stringify(v)); },
      remove(k) { globalThis.__store.delete(k); }
    };
    export const API = {
      get: async () => ({ success: true }),
      post: async () => ({ success: true }),
      put: async () => ({ success: true }),
      delete: async () => ({ success: true }),
      request: async () => ({ success: true })
    };
    export class Devices { static async enumerate() { return { cameras: [], microphones: [], speakers: [] }; } static populateSelect(){} }
    export const Utils = {
      shrinkImageDataUrl: async v => v,
      toDataUrl: async () => '',
      clamp: (v, a, b) => Math.min(Math.max(v, a), b),
      randId: () => Math.random().toString(36).slice(2),
      sound: async () => {},
      isMobile: () => false
    };
    export class SoundStore { static async get() { return null; } static async put() {} }
    `;

  g.__store = new Map();
  g.URLSearchParams = globalThis.URLSearchParams;

  const roomFile = path.join(process.cwd(), 'frontend/assets/js/room.js');
  const roomCode = fs.readFileSync(roomFile, 'utf8');
  // `import` de um módulo data: não resolve caminhos relativos, então o
  // utils.js do app é trocado pelo stub embutido antes de carregar.
  const utilsUrl = 'data:text/javascript;base64,' + Buffer.from(utilsStub, 'utf8').toString('base64');
  const inlined = roomCode.replace(/from '\.\/utils\.js[^']*'/, `from '${utilsUrl}'`);
  // O script precisa enxergar as funÃ§Ãµes internas: anexo os ganchos ao final
  // do prÃ³prio cÃ³digo, no mesmo escopo do mÃ³dulo.
  const withHooks = inlined + `
;\nglobalThis.__roomHooks = {
      startScreenShare,
      switchScreenShare,
      stopScreenShare,
      autoAdjustTab,
      selectParticipant,
      setViewTab,
      renderAll,
      flagsOf,
      showSelfScreenTab,
      enterMultiTab,
      openMultiPicker,
      selectMultiParticipant,
      syncMultiState,
      toggleSplit
    };`;

  await import('data:text/javascript;base64,' + Buffer.from(withHooks, 'utf8').toString('base64'));

  return { state: g.__roomDebug.state, doc, globals: g, hooks: g.__roomHooks };
}

function storage() {
  const map = new Map();
  return {
    getItem: k => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: k => map.delete(k),
    clear: () => map.clear()
  };
}

