const targets = await (await fetch('http://127.0.0.1:9222/json')).json();
const target = targets.find((t) => t.type === 'page');
const ws = new WebSocket(target.webSocketDebuggerUrl);
let id = 1; const pending = new Map();
ws.onmessage = (event) => { const m = JSON.parse(event.data); if (!m.id) return; const p = pending.get(m.id); if (!p) return; pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); };
await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
function send(method, params = {}) { return new Promise((resolve, reject) => { const n = id++; pending.set(n, { resolve, reject }); ws.send(JSON.stringify({ id: n, method, params })); }); }
const expression = `(() => {
  const b = document.getElementById('toggle-screen-btn');
  if (!b) return { error: 'missing' };
  const s = getComputedStyle(b);
  const rules = [];
  for (const sheet of document.styleSheets) {
    try {
      for (const rule of sheet.cssRules) {
        if (rule.selectorText && rule.selectorText.includes('toggle-screen')) rules.push({ href: sheet.href, selector: rule.selectorText, css: rule.style.cssText });
      }
    } catch (e) { rules.push({ href: sheet.href, error: String(e) }); }
  }
  return {
    bodyClass: document.body.className,
    attr: b.getAttribute('aria-pressed'),
    className: b.className,
    inline: b.getAttribute('style'),
    color: s.color, background: s.backgroundColor, border: s.borderTopColor,
    live: s.getPropertyValue('--live'), accentSoft: s.getPropertyValue('--accent-soft'), text: s.getPropertyValue('--text'),
    sheets: [...document.styleSheets].map((sheet) => sheet.href),
    rules
  };
})()`;
const result = await send('Runtime.evaluate', { expression, returnByValue: true });
console.log(JSON.stringify(result.result.value, null, 2));
ws.close();