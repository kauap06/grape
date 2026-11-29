import fs from 'node:fs/promises';

const targets = await (await fetch('http://127.0.0.1:9222/json')).json();
const target = targets.find((t) => t.type === 'page' && t.url.startsWith('https://localhost:8443'));
if (!target) throw new Error('CDP page target not found');
const ws = new WebSocket(target.webSocketDebuggerUrl);
let nextId = 1;
const pending = new Map();
const waiters = new Map();
ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  if (message.id) {
    const entry = pending.get(message.id);
    if (!entry) return;
    pending.delete(message.id);
    clearTimeout(entry.timer);
    if (message.error) entry.reject(new Error(message.error.message));
    else entry.resolve(message.result);
    return;
  }
  const list = waiters.get(message.method) || [];
  waiters.delete(message.method);
  for (const resolve of list) resolve(message.params);
};
await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
function send(method, params = {}, timeout = 25000) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    const timer = setTimeout(() => { pending.delete(id); reject(new Error('CDP timeout: ' + method)); }, timeout);
    pending.set(id, { resolve, reject, timer });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
function once(method, timeout = 45000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Event timeout: ' + method)), timeout);
    const wrapped = (params) => { clearTimeout(timer); resolve(params); };
    const list = waiters.get(method) || [];
    list.push(wrapped);
    waiters.set(method, list);
  });
}
await send('Page.enable');
await send('Runtime.enable');
await send('Network.enable');
await send('Network.setCacheDisabled', { cacheDisabled: true });
await send('Network.clearBrowserCache');
const loaded = once('Page.loadEventFired');
await send('Page.reload', { ignoreCache: true });
await loaded;
await new Promise((resolve) => setTimeout(resolve, 1500));
const expression = `(() => {
  const nav = performance.getEntriesByType('navigation')[0] || {};
  const resources = performance.getEntriesByType('resource').map((entry) => ({
    name: entry.name.split('/').pop(),
    type: entry.initiatorType,
    transfer: entry.transferSize,
    encoded: entry.encodedBodySize,
    decoded: entry.decodedBodySize,
    duration: Math.round(entry.duration)
  }));
  const logo = document.querySelector('.logo-mark');
  const fcp = performance.getEntriesByName('first-contentful-paint')[0];
  const lcp = performance.getEntriesByType('largest-contentful-paint').slice(-1)[0];
  return {
    title: document.title,
    url: location.href,
    navigation: {
      ttfb: Math.round(nav.responseStart || 0),
      domContentLoaded: Math.round(nav.domContentLoadedEventEnd || 0),
      load: Math.round(nav.loadEventEnd || 0),
      transfer: nav.transferSize || 0,
      encoded: nav.encodedBodySize || 0,
      decoded: nav.decodedBodySize || 0
    },
    fcp: fcp ? Math.round(fcp.startTime) : null,
    lcp: lcp ? Math.round(lcp.startTime) : null,
    resourceCount: resources.length,
    resourceTransfer: resources.reduce((sum, entry) => sum + entry.transfer, 0),
    resourceDecoded: resources.reduce((sum, entry) => sum + entry.decoded, 0),
    resources,
    logo: logo ? { complete: logo.complete, naturalWidth: logo.naturalWidth, naturalHeight: logo.naturalHeight, src: logo.currentSrc } : null,
    favicon: document.querySelector('link[rel=icon]') ? document.querySelector('link[rel=icon]').href : null,
    domNodes: document.querySelectorAll('*').length
  };
})()`;
const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
const metrics = result.result.value;
await fs.writeFile('C:\\Users\\kaua\\Documents\\grape-app\\build\\validation-1.0.7\\home-metrics.json', JSON.stringify(metrics, null, 2), 'utf8');
const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
await fs.writeFile('C:\\Users\\kaua\\Documents\\grape-app\\build\\validation-1.0.7\\home.png', Buffer.from(shot.data, 'base64'));
const shareExpression = `(async () => {
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = '/assets/css/room.css?v=share-test';
  document.head.appendChild(link);
  await new Promise((resolve, reject) => { link.onload = resolve; link.onerror = reject; });
  const room = document.createElement('div');
  room.className = 'room';
  room.style.cssText = 'position:fixed;left:0;top:0;width:420px;height:140px;display:block;z-index:99999';
  room.innerHTML = '<div class="dock-main" style="position:absolute;left:16px;top:16px;display:flex"><button id="toggle-screen-btn" class="dock-btn" aria-pressed="true" aria-label="Compartilhar tela"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg></button></div>';
  document.body.appendChild(room);
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const button = document.getElementById('toggle-screen-btn');
  const style = getComputedStyle(button);
  const rect = button.getBoundingClientRect();
  const value = {
    color: style.color,
    backgroundColor: style.backgroundColor,
    borderColor: style.borderTopColor,
    dot: !!document.querySelector('.dock-dot'),
    width: Math.round(rect.width),
    height: Math.round(rect.height)
  };
  room.remove();
  link.remove();
  return value;
})()`;
const share = await send('Runtime.evaluate', { expression: shareExpression, returnByValue: true, awaitPromise: true });
console.log(JSON.stringify({ metrics, share: share.result.value }, null, 2));
ws.close();