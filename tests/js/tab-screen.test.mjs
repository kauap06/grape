/**
 * Testes da sala sem navegador.
 *
 * `room-harness.mjs` carrega o `frontend/assets/js/room.js` real num DOM mÃ­nimo
 * falso (sem rede, sem WebRTC) e devolve os ganchos internos. Cada teste
 * dirige as funÃ§Ãµes de verdade e confere o resultado, entÃ£o dÃ¡ para validar a
 * lÃ³gica de navegaÃ§Ã£o entre VÃ­deo, Todos, Tela e Multistream sem duas mÃ¡quinas.
 *
 * Rodar: node tests/js/tab-screen.test.mjs  (imprime PASS/FAIL e sai com cÃ³digo
 * de erro se algo falhar)
 */
import { loadRoom } from './room-harness.mjs';

const lines = [];
const check = (name, actual, expected) => {
  const ok = JSON.stringify(actual) === JSON.stringify(expected);
  lines.push(`${ok ? 'PASS' : 'FAIL'}  ${name} -> ${JSON.stringify(actual)}${ok ? '' : '  (esperado ' + JSON.stringify(expected) + ')'}`);
  return ok;
};
const log = (...a) => lines.push(a.join(' '));
lines.push = (...args) => Array.prototype.push.apply(lines, args);

process.on('uncaughtException', e => lines.push('UNCAUGHT ' + e.message));
process.on('unhandledRejection', e => lines.push('REJECTED ' + (e?.message ?? e)));

function fakeDisplayMedia() {
  const track = { kind: 'video', label: 'Tela 1', readyState: 'live', muted: false, addEventListener() {}, removeEventListener() {}, stop() {}, applyConstraints: async () => {}, getSettings: () => ({ width: 1280, height: 720, frameRate: 30 }) };
  return { id: 'fake', getTracks: () => [track], getVideoTracks: () => [track], getAudioTracks: () => [] };
}

const { state, hooks } = await loadRoom({ fakeStream: fakeDisplayMedia() });
const wait = ms => new Promise(r => setTimeout(r, ms));

const self = { session_id: 'self', display_name: 'Eu', metadata: { screenShare: false } };
const guest = { session_id: 'guest', display_name: 'Convidado', metadata: { screenShare: false } };
state.sessionId = 'self';
state.isHost = true;
state.participants.clear();
state.participants.set('self', self);
state.participants.set('guest', guest);
state.order = ['self', 'guest'];
state.view.sessionId = 'self';
state.view.tab = 'camera';
state.view.tabPref.clear();
state.view.tabPref.set('self', 'camera');
state.view.grid = false;

// --- A. Eu comeÃ§o a transmitir estando na aba VÃ­deo -------------------------
hooks.renderAll();
await hooks.startScreenShare();
await wait(150);
check('A1 aba ao iniciar minha transmissÃ£o (estava em VÃ­deo)', state.view.tab, 'screen');
check('A2 preferÃªncia salva tambÃ©m vira tela', state.view.tabPref.get('self'), 'screen');
check('A3 transmissÃ£o ativa', state.media.screenShare, true);

// --- B. Eu comeÃ§o a transmitir com a grade (Todos) aberta -------------------
hooks.stopScreenShare();
await wait(1100);
state.view.grid = true;
state.view.tab = 'camera';
hooks.renderAll();
await hooks.startScreenShare();
await wait(150);
check('B1 aba ao iniciar transmissÃ£o estando em Todos', state.view.tab, 'screen');
check('B2 grade fechada', state.view.grid, false);

// --- C. Eu comeÃ§o a transmitir dentro do workspace VÃ¡rias telas ------------
hooks.stopScreenShare();
await wait(1100);
state.view.grid = false;
state.view.tab = 'camera';
const other = { session_id: 'other', display_name: 'Outro', metadata: { screenShare: true } };
state.participants.set('other', other);
state.order = ['self', 'guest', 'other'];
hooks.renderAll();
hooks.selectMultiParticipant('other');
log('C0 antes:', JSON.stringify({ tab: state.view.tab, multiCreated: state.view.multi.created, participants: state.view.multi.participants }));
await hooks.startScreenShare();
await wait(150);
check('C1 aba apÃ³s eu iniciar transmissÃ£o no Multistream', state.view.tab, 'multi');

// --- D. Outra pessoa comeÃ§a a transmitir enquanto eu estou na aba VÃ­deo dela
hooks.stopScreenShare();
await wait(1100);
state.view.tab = 'camera';
state.view.multi.created = false;
state.view.tabPref.set('guest', 'camera');
state.view.sessionId = 'guest';
state.participants.get('guest').metadata.screenShare = false;
hooks.renderAll();
const before = hooks.flagsOf('guest');
state.participants.get('guest').metadata = { ...state.participants.get('guest').metadata, screenShare: true };
hooks.autoAdjustTab('guest', before, hooks.flagsOf('guest'));
check('D1 aba ao outro comeÃ§ar a transmitir', state.view.tab, 'screen');

// --- E. Outra pessoa PARA de transmitir: volta para VÃ­deo -------------------
state.view.tab = 'screen';
const beforeStop = hooks.flagsOf('guest');
state.participants.get('guest').metadata = { ...state.participants.get('guest').metadata, screenShare: false };
hooks.autoAdjustTab('guest', beforeStop, hooks.flagsOf('guest'));
check('E1 aba ao outro parar de transmitir', state.view.tab, 'camera');

// --- F. Clicar numa pessoa que transmite abre direto na Tela ---------------
state.view.tabPref.set('other', 'camera');
hooks.selectParticipant('other', { manual: true });
check('F1 aba ao selecionar quem transmite (preferÃªncia VÃ­deo)', state.view.tab, 'screen');
state.participants.get('other').metadata.screenShare = false;
state.view.tab = 'camera';
hooks.selectParticipant('other', { manual: true });
check('F2 aba ao selecionar quem nÃ£o transmite', state.view.tab, 'camera');

// --- G. O botÃ£o do navegador encerra a captura: volta para VÃ­deo -----------
state.participants.get('self').metadata.screenShare = true;
state.media.screenShare = true;
state.view.sessionId = 'self';
state.view.tab = 'screen';
hooks.stopScreenShare();
await wait(150);
check('G1 aba ao encerrar minha transmissÃ£o', state.view.tab, 'camera');

const failures = lines.filter(l => l.startsWith('FAIL'));
lines.push('---');
lines.push(failures.length ? `FALHAS: ${failures.length}` : 'TODOS OS CASOS PASSARAM');
const report = lines.join('\n');
console.log(report);
if (failures.length) process.exitCode = 1;
