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
    const entry = pending.get(message.id); if (!entry) return;
    pending.delete(message.id); clearTimeout(entry.timer);
    if (message.error) entry.reject(new Error(message.error.message)); else entry.resolve(message.result);
    return;
  }
  const list = waiters.get(message.method) || []; waiters.delete(message.method);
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
async function evaluate(expression) {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text || 'evaluation failed');
  return result.result.value;
}
await send('Page.enable');
await send('Runtime.enable');
const before = await evaluate("location.href");
if (!before.includes('/room.php')) {
  await evaluate(`(() => {
    const name = document.getElementById('display-name');
    if (name) { name.value = 'Teste 1.0.7'; name.dispatchEvent(new Event('input', { bubbles: true })); }
    const room = document.getElementById('room-name');
    if (room) { room.value = 'Teste 1.0.7'; room.dispatchEvent(new Event('input', { bubbles: true })); }
    const button = document.getElementById('create-room-btn');
    if (!button) throw new Error('create button not found');
    button.click();
    return true;
  })()`);
  const deadline = Date.now() + 30000;
  let href = before;
  while (Date.now() < deadline) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    try { href = await evaluate('location.href'); } catch { continue; }
    if (href.includes('/room.php')) break;
  }
  if (!href.includes('/room.php')) throw new Error('room navigation timed out: ' + href);
}
await new Promise((resolve) => setTimeout(resolve, 2500));
const info = await evaluate(`(() => {
  const button = document.getElementById('toggle-screen-btn');
  if (!button) throw new Error('share button not found');
  button.setAttribute('aria-pressed', 'true');
  const style = getComputedStyle(button);
  const badge = [...document.querySelectorAll('.host-badge, .person-badge, .role-badge, [class*=badge]')].map((node) => node.textContent.trim()).filter(Boolean);
  return {
    href: location.href,
    title: document.title,
    color: style.color,
    backgroundColor: style.backgroundColor,
    borderColor: style.borderTopColor,
    dot: !!document.querySelector('.dock-dot'),
    badge: [...new Set(badge)],
    hasAnfitriao: document.body.innerText.toLowerCase().includes('anfitri'),
    hasHost: document.body.innerText.toLowerCase().includes('host'),
    participants: document.querySelectorAll('.person[data-id]').length
  };
})()`);
const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
await fs.writeFile('C:\\Users\\kaua\\Documents\\grape-app\\build\\validation-1.0.7\\room.png', Buffer.from(shot.data, 'base64'));
console.log(JSON.stringify(info, null, 2));
ws.close();