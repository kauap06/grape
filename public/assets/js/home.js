/**
 * Gaming Calls Platform - Home Page Logic
 */

import { Logger, Toast, Storage, API, Devices, Utils, SoundStore, RoomCode } from './utils.js?v=20261130';

const MAX_DISPLAY_NAME = 20;

function clampDisplayName(value) {
  return String(value ?? '').slice(0, MAX_DISPLAY_NAME);
}

// ============================================
// State
// ============================================
const state = {
  displayName: '',
  avatar: '',
  preferences: {
    autoMute: true,
    autoVideo: false
  },
  availableAvatars: [
    // Avatar padrão (sem foto): cor sólida discreta, apenas para o preview
    { type: 'gradient', color: '#52525b' },
  ]
};

// Descoberta local: estado separado do perfil para nao afetar o restante da home.
const discovery = {
  rooms: [],
  network: null,
  loading: true,
  inFlight: false,
  failures: 0,
  timer: null,
  lastFetchAt: 0,
  renderedSignature: null
};

// ============================================
// DOM Elements
// ============================================
const elements = {};

// ============================================
// Initialization
// ============================================
document.addEventListener('DOMContentLoaded', async () => {
  Logger.log('Home page initializing...');
  
  cacheElements();
  loadPreferences();
  await Promise.race([
    loadCustomSounds(),
    new Promise(resolve => setTimeout(resolve, 1500))
  ]);
  setupEventListeners();
 updateAvatarPreview();
 await loadDevices();
 renderQuickSettings();

 navigateTo(viewFromHash());
 startDiscovery();

  // Link de convite inválido: o room.php redireciona para cá com o aviso.
  if (new URLSearchParams(window.location.search).get('error') === 'invalid_room') {
    Toast.error('Sala não encontrada');
  }

  Logger.log('Home page ready');
});

function cacheElements() {
  // Form elements
  elements.displayName = document.getElementById('display-name');
  elements.avatarPreview = document.getElementById('avatar-preview');
  elements.avatarInitials = document.getElementById('avatar-initials');
  elements.avatarUpload = document.getElementById('avatar-upload');
  elements.customAvatarBtn = document.getElementById('custom-avatar-btn');
  elements.saveProfileBtn = document.getElementById('save-profile-btn');
  elements.resetDataBtn = document.getElementById('reset-data-btn');
  elements.removeAvatarBtn = document.getElementById('remove-avatar-btn');
  elements.avatarBtnLabel = document.getElementById('avatar-btn-label');
  
  // Preference checkboxes
  elements.autoMute = document.getElementById('auto-mute');
  
  // Action buttons
  elements.createRoomBtn = document.getElementById('create-room-btn');
  elements.joinRoomBtn = document.getElementById('join-room-btn');
  elements.roomName = document.getElementById('room-name');
  elements.maxParticipants = document.getElementById('max-participants');
  elements.inviteCode = document.getElementById('invite-code');
  elements.activeRooms = document.getElementById('active-rooms');
  elements.roomsList = document.getElementById('rooms-list');
  elements.roomsEmpty = document.getElementById('rooms-empty');
  elements.roomsEmptyTitle = document.getElementById('rooms-empty-title');
  elements.roomsEmptyDetail = document.getElementById('rooms-empty-detail');
  elements.discoveryMeta = document.getElementById('discovery-meta');
  elements.discoveryMetaText = document.getElementById('discovery-meta-text');
  elements.discoveryCount = document.getElementById('discovery-count');
  elements.refreshRoomsBtn = document.getElementById('refresh-rooms-btn');

  // Ajustes rapidos (coluna direita) e atalho "Todas as configuracoes"
  elements.settingsBtnQuick = document.getElementById('settings-btn-quick');
  elements.quickTiles = Array.from(document.querySelectorAll('.quick-tile'));
  elements.quickVideoValue = document.getElementById('quick-video-value');
  elements.quickAudioValue = document.getElementById('quick-audio-value');
  elements.quickCameraValue = document.getElementById('quick-camera-value');
  
  // Navegacao entre as paginas do app
  elements.workspace = document.querySelector('.workspace');
  elements.views = Array.from(document.querySelectorAll('[data-view-panel]'));
  elements.navButtons = Array.from(document.querySelectorAll('[data-nav]'));
  
  // Sons personalizados
  elements.soundSettingsList = document.getElementById('sound-settings-list');
  elements.cameraSelect = document.getElementById('camera-select');
  elements.micSelect = document.getElementById('mic-select');
  elements.speakerSelect = document.getElementById('speaker-select');
  elements.testMediaBtn = document.getElementById('test-media-btn');
  
  // Settings preferences
  elements.compactMode = document.getElementById('compact-mode');
  elements.videoQuality = document.getElementById('video-quality');
  elements.maxBitrate = document.getElementById('max-bitrate');
  elements.maxBitrateValue = document.getElementById('max-bitrate-value');

  // Certificado HTTPS
  elements.caStatus = document.getElementById('ca-status');
  elements.caTitle = document.getElementById('ca-title');
  elements.caDetail = document.getElementById('ca-detail');
  elements.caHint = document.getElementById('ca-hint');
  elements.caPaths = document.getElementById('ca-paths');
  elements.caCertPath = document.getElementById('ca-cert-path');
  elements.caInstallerRow = document.getElementById('ca-installer-row');
  elements.caInstallerPath = document.getElementById('ca-installer-path');
  elements.caCheckBtn = document.getElementById('ca-check-btn');
}

function setupEventListeners() {
  // Perfil
  elements.displayName.addEventListener('input', enforceDisplayNameLimit);
  elements.displayName.addEventListener('input', debounce(saveDisplayName, 300));
  elements.saveProfileBtn.addEventListener('click', saveProfile);
  elements.resetDataBtn?.addEventListener('click', resetUserData);
  elements.customAvatarBtn.addEventListener('click', () => elements.avatarUpload.click());
  elements.avatarPreview.addEventListener('click', () => elements.avatarUpload.click());
  elements.avatarUpload.addEventListener('change', handleAvatarUpload);
  elements.removeAvatarBtn?.addEventListener('click', removeAvatar);

  // Navegacao entre as quatro paginas
  elements.navButtons.forEach((button) => {
    button.addEventListener('click', () => navigateTo(button.dataset.nav));
  });
  window.addEventListener('hashchange', () => showView(viewFromHash()));

  // Preferencias que valem para as proximas chamadas
  elements.autoMute?.addEventListener('change', () => {
    savePreference('autoMute', elements.autoMute.checked);
  });
  elements.compactMode?.addEventListener('change', () => {
    applyCompactMode(elements.compactMode.checked);
  });

  // Salas
  elements.createRoomBtn.addEventListener('click', createRoom);
  elements.joinRoomBtn.addEventListener('click', joinRoom);
  elements.inviteCode.addEventListener('input', (e) => {
    // O campo aceita codigo ou link completo. Nao destruir a URL ao colar.
    const value = e.target.value;
    if (value.includes('://') || value.includes('/') || value.includes('.') || value.includes(':')) return;
    e.target.value = value.toUpperCase().replace(/[^A-Z0-9]/g, '');
  });

  // Link de convite (/?code=ABC123): ja preenche o codigo da sala
  const codeFromLink = new URLSearchParams(window.location.search).get('code');
  if (codeFromLink) {
    elements.inviteCode.value = codeFromLink.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 12);
    elements.inviteCode.focus();
  }

  elements.refreshRoomsBtn?.addEventListener('click', () => {
    refreshDiscovery({ manual: true });
  });

  // Ajustes rapidos: cada cartao abre Configuracoes no controle que resume
  elements.settingsBtnQuick?.addEventListener('click', () => navigateTo('settings'));
  elements.quickTiles.forEach((tile) => {
    tile.addEventListener('click', () => openSetting(tile.dataset.setting));
  });

  // Dispositivos salvam ao trocar: sem botao de confirmar
  [elements.cameraSelect, elements.micSelect, elements.speakerSelect].forEach((select) => {
    select?.addEventListener('change', persistDevices);
  });
  elements.videoQuality?.addEventListener('change', persistVideoPreferences);
  elements.maxBitrate?.addEventListener('input', updateBitrateLabel);
  elements.maxBitrate?.addEventListener('change', persistVideoPreferences);
  elements.testMediaBtn?.addEventListener('click', testMediaDevices);
  // Hotplug: atualiza a lista e os seletores sem recarregar a pagina.
  Devices.subscribe(() => loadDevices());

  // Sons
  elements.soundSettingsList?.addEventListener('click', handleSoundListClick);
  elements.soundSettingsList?.addEventListener('change', handleSoundInputChange);

  // Certificado HTTPS
  elements.caCheckBtn?.addEventListener('click', refreshCaStatus);

  // Enter
  elements.roomName.addEventListener('keydown', (e) => { if (e.key === 'Enter') createRoom(); });
  elements.inviteCode.addEventListener('keydown', (e) => { if (e.key === 'Enter') joinRoom(); });
  elements.roomsList.addEventListener('click', (e) => {
    const button = e.target.closest('[data-room-code]');
    if (button && !button.disabled) joinDiscoveredRoom(button.dataset.roomCode);
  });
}

// ============================================
// Navegacao
// ============================================
const ROUTES = { home: 'inicio', settings: 'configuracoes', sounds: 'sons', about: 'sobre' };
const VIEW_TITLES = { home: 'Grape', settings: 'Configurações · Grape', sounds: 'Sons · Grape', about: 'Sobre · Grape' };

function viewFromHash() {
  const hash = window.location.hash.replace(/^#/, '');
  const found = Object.keys(ROUTES).find((name) => ROUTES[name] === hash);
  return found || 'home';
}

// Troca a pagina sem abrir janelas: a barra lateral continua visivel.
function navigateTo(name) {
  const safe = ROUTES[name] ? name : 'home';
  const hash = '#' + ROUTES[safe];
  if (window.location.hash !== hash) window.history.replaceState(null, '', hash);
  showView(safe);
}

function showView(name) {
  const safe = ROUTES[name] ? name : 'home';
  elements.views.forEach((view) => {
    view.hidden = view.dataset.viewPanel !== safe;
  });
  elements.navButtons.forEach((button) => {
    const active = button.dataset.nav === safe;
    button.classList.toggle('is-active', active);
    if (active) button.setAttribute('aria-current', 'page');
    else button.removeAttribute('aria-current');
  });
  document.body.dataset.view = safe;
  document.title = VIEW_TITLES[safe];
  if (elements.workspace) elements.workspace.scrollTop = 0;
  if (safe === 'sounds') renderSoundSettings();
  if (safe === 'settings') refreshCaStatus();
}

// Abre Configuracoes ja posicionado no bloco do cartao tocado.
function openSetting(kind) {
  const targets = {
    video: elements.videoQuality,
    audio: elements.micSelect,
    camera: elements.cameraSelect
  };
  const target = targets[kind] || elements.cameraSelect;

  if (kind === 'audio' && !elements.micSelect?.options.length) {
    Toast.warning('Nenhum microfone encontrado');
    return;
  }

  navigateTo('settings');
  window.setTimeout(() => {
    if (document.body.dataset.view !== 'settings') return;
    const anchor = target?.closest('.form-group') || target;
    anchor?.scrollIntoView({ block: 'center' });
    target?.focus({ preventScroll: true });
  }, 60);
}

// Resumo dos ajustes rapidos: cada cartao mostra o valor que vale agora.
function renderQuickSettings() {
  if (!elements.quickVideoValue) return;

  const ui = Storage.get('uiPreferences', {});
  const quality = ui.videoQuality || 'auto';
  const bitrate = Number(ui.maxBitrate) || 2500;
  const bitrateLabel = (bitrate / 1000).toFixed(bitrate % 1000 === 0 ? 0 : 1) + ' Mbps';
  const qualityLabel = quality === 'auto' ? 'Automático' : quality;
  elements.quickVideoValue.textContent = qualityLabel + ' · ' + bitrateLabel;
  elements.quickVideoValue.title = 'Resolução e taxa de bits usadas nas chamadas';

  const mic = friendlyDeviceLabel(elements.micSelect?.selectedOptions?.[0]?.textContent);
  const camera = friendlyDeviceLabel(elements.cameraSelect?.selectedOptions?.[0]?.textContent);
  elements.quickAudioValue.textContent = mic || 'Padrão do sistema';
  elements.quickCameraValue.textContent = camera || 'Padrão do sistema';
  elements.quickAudioValue.title = elements.quickAudioValue.textContent;
  elements.quickCameraValue.title = elements.quickCameraValue.textContent;
}

// No resumo do inicio, mostra so o nome reconhecivel do aparelho. Os IDs
// tecnicos que o Chromium as vezes anexa ao rotulo ficam nas Configuracoes.
function friendlyDeviceLabel(label) {
  if (!label) return '';
  return label
    .replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)\s*$/i, '')
    .replace(/^(default|communications|padr[aã]o|comunica[cç][oõ]es)\s*[-–—:]\s*/i, '')
    .replace(/\s+/g, ' ')
    .trim();
}


function debounce(fn, delay) {
  let timeoutId;
  return (...args) => {
    clearTimeout(timeoutId);
    timeoutId = setTimeout(() => fn.apply(this, args), delay);
  };
}

// ============================================
// Preferences
// ============================================
function loadPreferences() {
  // Load from localStorage
  const saved = Storage.get('profile', {});
  state.displayName = clampDisplayName(saved.displayName || '');
  state.avatar = normalizeStoredAvatar(saved.avatar);
  state.preferences = { ...state.preferences, ...saved.preferences };
  // Nova regra: câmera desligada por padrão. Zera o valor antigo (true) uma única vez.
  if (!saved.cameraOffDefaultApplied) {
    state.preferences.autoVideo = false;
    savePreference('autoVideo', false); // grava o perfil já com a marca de migração
  }
  // Apply to UI
  elements.displayName.value = state.displayName;
  elements.autoMute.checked = state.preferences.autoMute;

  // Migração: opções de áudio removidas não devem continuar salvas no perfil.
  if (saved.preferences && typeof saved.preferences === 'object' && ('noiseSuppression' in saved.preferences || 'echoCancellation' in saved.preferences)) {
    delete state.preferences.noiseSuppression;
    delete state.preferences.echoCancellation;
    saveProfileToStorage();
  }

  // Interface e video salvos: os controles refletem o que vale agora
 const ui = Storage.get('uiPreferences', {});
 elements.compactMode.checked = !!ui.compactMode;
 applyCompactMode(!!ui.compactMode, true);
 if (ui.videoQuality && Array.from(elements.videoQuality.options).some((option) => option.value === ui.videoQuality)) {
 elements.videoQuality.value = ui.videoQuality;
 }
 const bitrate = Number(ui.maxBitrate) || 2500;
 elements.maxBitrate.value = String(bitrate);
 elements.maxBitrateValue.textContent = (bitrate / 1000).toFixed(bitrate % 1000 === 0 ? 0 : 1) + ' Mbps';

 // Update avatar preview
  updateAvatarPreview();
  renderQuickSettings();
}

function enforceDisplayNameLimit() {
  const input = elements.displayName;
  if (!input || input.value.length <= MAX_DISPLAY_NAME) return;
  const caret = input.selectionStart;
  input.value = input.value.slice(0, MAX_DISPLAY_NAME);
  if (caret != null) input.setSelectionRange(Math.min(caret, MAX_DISPLAY_NAME), Math.min(caret, MAX_DISPLAY_NAME));
}

function saveDisplayName() {
  state.displayName = clampDisplayName(elements.displayName.value.trim());
  if (elements.displayName.value !== state.displayName) elements.displayName.value = state.displayName;
}

function savePreference(key, value) {
  state.preferences[key] = value;
  saveProfileToStorage();
}

// Modo compacto: interruptor único que troca a interface para um visual
// minimalista (CSS em body.is-compact) e desliga timestamps/animações.
// O snapshot guarda o que o usuário tinha, para o "desligar" restaurar.
const COMPACT_PRESET = { showTimestamps: false, animationsEnabled: false };

function applyCompactMode(enabled, silent = false) {
  const ui = Storage.get('uiPreferences', {});

  if (enabled) {
    if (!ui.compactSnapshot) {
      Storage.set('uiPreferences', {
        ...ui,
        compactSnapshot: {
          showTimestamps: !!ui.showTimestamps,
          animationsEnabled: ui.animationsEnabled !== false
        }
      });
    }
    document.body.classList.add('is-compact');
    document.body.classList.add('no-animations');
  } else {
    const snap = ui.compactSnapshot;
    if (snap) {
      document.body.classList.toggle('no-animations', snap.animationsEnabled === false);
    } else {
      document.body.classList.remove('no-animations');
    }
    document.body.classList.remove('is-compact');
  }

  if (!silent) {
    Storage.set('uiPreferences', {
      ...Storage.get('uiPreferences', {}),
      compactMode: enabled,
      showTimestamps: enabled ? COMPACT_PRESET.showTimestamps : (ui.compactSnapshot?.showTimestamps ?? false),
      animationsEnabled: enabled ? COMPACT_PRESET.animationsEnabled : (ui.compactSnapshot?.animationsEnabled ?? true)
    });
  }
}

function saveProfile() {
  saveDisplayName();
  saveProfileToStorage();
  Toast.success('Perfil salvo');
}

function saveProfileToStorage() {
  return Storage.set('profile', {
    displayName: state.displayName,
    avatar: state.avatar,
    preferences: state.preferences,
    cameraOffDefaultApplied: true
  });
}

// Aceita o formato atual ({type,data}), o formato antigo (data URL crua) e
// JSON salvo por engano. Sem isso, uma foto válida podia voltar do storage e
// ser tratada como se não existisse, exibindo só a inicial.
function normalizeStoredAvatar(value) {
  if (!value) return '';
  if (typeof value === 'string') {
    if (value.startsWith('data:image/')) return { type: 'custom', data: value };
    try {
      const parsed = JSON.parse(value);
      if (parsed && typeof parsed === 'object') return normalizeStoredAvatar(parsed);
    } catch { /* não era JSON */ }
    return '';
  }
  if (value.type === 'custom' && value.data) return value;
  return value;
}

function updateAvatarPreview() {
  // Sem foto: mostra as iniciais sobre a cor padrão. Com foto: mostra a imagem.
  const normalized = normalizeStoredAvatar(state.avatar);
  const hasPhoto = !!(normalized && normalized.type === 'custom' && normalized.data);
  if (elements.avatarBtnLabel) elements.avatarBtnLabel.textContent = hasPhoto ? 'Trocar foto' : 'Escolher foto';
  if (elements.removeAvatarBtn) elements.removeAvatarBtn.hidden = !hasPhoto;
  if (elements.avatarPreview) {
    elements.avatarPreview.setAttribute('title', hasPhoto ? 'Trocar foto' : 'Adicionar foto');
    elements.avatarPreview.dataset.hasPhoto = hasPhoto ? 'true' : 'false';
  }
  const avatar = (normalized && normalized.type === 'custom' && normalized.data)
    ? normalized
    : state.availableAvatars[0];

  if (avatar.type === 'custom' && avatar.data) {
    elements.avatarPreview.style.background = 'none';
    elements.avatarPreview.innerHTML = `<img src="${avatar.data}" alt="Avatar" style="width:100%;height:100%;object-fit:cover;border-radius:50%;">`;
    elements.avatarInitials.textContent = '';
  } else {
    elements.avatarPreview.style.background = avatar.color;
    elements.avatarPreview.innerHTML = '';
    // A prévia é limpa ao remover uma foto; recria a inicial em vez de
    // atualizar uma referência que já saiu do DOM.
    const initials = document.createElement('span');
    initials.id = 'avatar-initials';
    initials.textContent = state.displayName ? state.displayName[0].toUpperCase() : '?';
    elements.avatarPreview.appendChild(initials);
    elements.avatarInitials = initials;
  }
}

let avatarUploadRevision = 0;

function handleAvatarUpload(e) {
  const file = e.target.files[0];
  e.target.value = '';
  if (!file) return;
  const revision = ++avatarUploadRevision;

  if (!file.type.startsWith('image/')) {
    Toast.error('Selecione uma imagem válida');
    return;
  }
  if (file.size > 5 * 1024 * 1024) {
    Toast.error('A imagem deve ter no máximo 5 MB');
    return;
  }

  const reader = new FileReader();
  reader.onload = async (event) => {
    const reduced = await Utils.shrinkImageDataUrl(event.target.result);
    if (revision !== avatarUploadRevision) return;
    if (!reduced) {
      Toast.error('Não foi possível processar a imagem. Tente outro arquivo');
      return;
    }
    state.avatar = { type: 'custom', data: reduced };
    updateAvatarPreview();
    const stored = saveProfileToStorage();
    const synced = await Storage.flush();
    if (revision !== avatarUploadRevision) return;
    if (!stored || !synced) {
      Toast.warning('Foto atualizada, mas a persistência local ou online falhou. Tente novamente');
    } else {
      Toast.success('Foto atualizada');
    }
  };
  reader.onerror = () => {
    if (revision === avatarUploadRevision) Toast.error('Não foi possível ler a imagem');
  };
  reader.readAsDataURL(file);
}


// Remover foto: volta para a inicial sem apagar o nome ou as preferencias.
async function removeAvatar() {
  if (!normalizeStoredAvatar(state.avatar)) return;
  avatarUploadRevision++;
  state.avatar = '';
  updateAvatarPreview();
  const stored = saveProfileToStorage();
  const synced = await Storage.flush();
  if (!stored || !synced) {
    Toast.warning('Foto removida, mas a persistencia local ou online falhou');
  } else {
    Toast.success('Foto removida');
  }
}

// ============================================
// Device Management
// ============================================
function deviceSelection() {
  const saved = Storage.get('devices', {});
  return {
    cameraId: elements.cameraSelect?.value || saved.cameraId || '',
    micId: elements.micSelect?.value || saved.micId || '',
    speakerId: elements.speakerSelect?.value || saved.speakerId || ''
  };
}

async function loadDevices() {
  const selected = deviceSelection();
  const devices = await Devices.enumerate();
  Devices.populateSelect(elements.cameraSelect, devices.cameras, selected.cameraId);
  Devices.populateSelect(elements.micSelect, devices.microphones, selected.micId);
  Devices.populateSelect(elements.speakerSelect, devices.speakers, selected.speakerId);
}

// Câmera e microfone são testados separadamente: um aparelho em uso por
// outra aba ou programa (NotReadableError) não esconde o resultado do outro.
async function testMediaDevices() {
  const testar = async (video) => {
    const constraints = await Devices.getConstraints(video, !video, {
      deviceId: elements.cameraSelect.value || undefined,
      audioDeviceId: elements.micSelect.value || undefined
    });
    try {
      const stream = await navigator.mediaDevices.getUserMedia(constraints);
      stream.getTracks().forEach(track => track.stop());
      return null;
    } catch (e) {
      Logger.warn(`Media test failed (${video ? 'video' : 'audio'}):`, e);
      return e;
    }
  };

  const [erroCamera, erroMic] = await Promise.all([testar(true), testar(false)]);

  const mensagem = (erro, camera) => {
    switch (erro?.name) {
      case 'NotAllowedError':
      case 'SecurityError':
        return `Permissão de ${camera ? 'câmera' : 'microfone'} negada`;
      case 'NotReadableError':
      case 'TrackStartError':
        return camera ? 'A câmera está em uso' : 'O microfone está em uso';
      case 'NotFoundError':
      case 'DevicesNotFoundError':
        return camera ? 'Nenhuma câmera encontrada' : 'Nenhum microfone encontrado';
      default:
        return camera ? 'Não foi possível testar a câmera' : 'Não foi possível testar o microfone';
    }
  };

  const negado = (erro) => erro?.name === 'NotAllowedError' || erro?.name === 'SecurityError';

  if (!erroCamera && !erroMic) {
    Toast.success('Dispositivos funcionando');
  } else if (erroCamera && erroMic && negado(erroCamera) && negado(erroMic)) {
    Toast.error('Permissão de câmera e microfone negada');
  } else if (!erroCamera) {
    Toast.warning(`Câmera funcionando. ${mensagem(erroMic, false)}`);
  } else if (!erroMic) {
    Toast.warning(`Microfone funcionando. ${mensagem(erroCamera, true)}`);
  } else {
    Toast.error(`${mensagem(erroCamera, true)}. ${mensagem(erroMic, false)}`);
  }
  // O teste libera a permissão e revela os nomes reais dos aparelhos.
  loadDevices();
}

// ---- Certificado HTTPS ------------------------------------------------
// O Caddy usa uma CA própria ("tls internal"). Sem ela instalada o navegador
// avisa e bloqueia câmera/microfone. O endpoint devolve o caminho do .crt
// neste PC e se ele já está na loja de raízes confiáveis do Windows.
function renderCaStatus(data) {
  if (!elements.caStatus) return;

  const set = (state, title, detail, hint) => {
    elements.caStatus.dataset.state = state;
    elements.caTitle.textContent = title;
    elements.caDetail.textContent = detail || '';
    elements.caHint.textContent = hint || '';
    elements.caHint.hidden = !hint;
  };

  if (!data) {
    set('error', 'Não foi possível verificar', 'O servidor não respondeu');
    elements.caPaths.hidden = true;
    return;
  }

  if (!data.certPath) {
    set('error', 'Certificado não encontrado', 'Nenhum arquivo da CA neste PC',
      'Inicie o Grape com bin\\start-host.bat para gerar o certificado e depois execute o instalador deploy\\ca\\install-ca.bat.');
  } else if (data.installed === true && data.expired) {
    set('warn', 'Instalado, mas vencido', 'O navegador pode voltar a avisar',
      'Rode deploy\\ca\\renew-cert.bat e instale o certificado de novo.');
  } else if (data.installed === true) {
    const lojas = data.stores?.length ? ` (${data.stores.join(' e ')})` : '';
    set('ok', 'Instalado', `Raiz confiável neste PC${lojas}`);
  } else if (data.installed === false) {
    set('warn', 'Não instalado', 'Verificado neste PC',
      'Rode o instalador abaixo neste PC para o navegador confiar no certificado e abrir o Grape por HTTPS sem aviso.');
  } else {
    set('warn', 'Não foi possível verificar', data.platform === 'Windows' ? 'Verificação indisponível' : 'Disponível só no Windows');
  }

  elements.caPaths.hidden = !data.certPath;
  if (data.certPath) {
    elements.caCertPath.textContent = data.certPath;
    elements.caInstallerRow.hidden = !data.installerPath;
    elements.caInstallerPath.textContent = data.installerPath || '';
  }
}

async function refreshCaStatus() {
  if (!elements.caStatus) return;
  if (elements.caCheckBtn) elements.caCheckBtn.disabled = true;
  elements.caStatus.dataset.state = 'checking';
  elements.caTitle.textContent = 'Verificando…';
  elements.caDetail.textContent = '';
  elements.caHint.hidden = true;
  try {
    renderCaStatus(await API.get('/api/ca-status.php'));
  } catch (e) {
    Logger.warn('CA status failed:', e);
    renderCaStatus(null);
  } finally {
    if (elements.caCheckBtn) elements.caCheckBtn.disabled = false;
  }
}

function persistDevices() {
  Storage.set('devices', {
    cameraId: elements.cameraSelect.value || null,
    micId: elements.micSelect.value || null,
    speakerId: elements.speakerSelect.value || null
  });
  renderQuickSettings();
}

function updateBitrateLabel() {
  const value = Number(elements.maxBitrate.value) || 2500;
  elements.maxBitrateValue.textContent = (value / 1000).toFixed(value % 1000 === 0 ? 0 : 1) + ' Mbps';
}

function persistVideoPreferences() {
  Storage.set('uiPreferences', {
    ...Storage.get('uiPreferences', {}),
    videoQuality: elements.videoQuality.value,
    maxBitrate: Number(elements.maxBitrate.value) || 2500
  });
  renderQuickSettings();
}

// ============================================
// Sons personalizados// ============================================
// Sons personalizados
// ============================================
const customSounds = {}; // key -> { url, name }
let soundPreviewAudio = null;

async function loadCustomSounds() {
  try {
    const saved = await SoundStore.readAll();
    saved.forEach(({ key, value }) => {
      if (!SoundStore.defaults[key] || !value?.blob) return;
      customSounds[key] = {
        url: URL.createObjectURL(value.blob),
        name: (value.name || 'Som personalizado').slice(0, 120)
      };
    });
  } catch (e) {
    Logger.warn('Custom sounds unavailable:', e);
  }
  renderSoundSettings();
}

function setCustomSound(key, blob, name) {
  const previous = customSounds[key];
  if (previous?.url) URL.revokeObjectURL(previous.url);
  customSounds[key] = {
    url: URL.createObjectURL(blob),
    name: (name || 'Som personalizado').slice(0, 120)
  };
}

function clearCustomSound(key) {
  const previous = customSounds[key];
  if (previous?.url) URL.revokeObjectURL(previous.url);
  delete customSounds[key];
}

function renderSoundSettings() {
  const list = elements.soundSettingsList;
  if (!list) return;
  list.querySelectorAll('[data-sound-row]').forEach(row => {
    const key = row.dataset.soundRow;
    const custom = customSounds[key];
    const status = row.querySelector('[data-sound-status]');
    const remove = row.querySelector('[data-sound-remove]');
    if (custom) {
      if (status) {
        status.textContent = custom.name;
        status.title = custom.name;
      }
      if (remove) remove.hidden = false;
      row.dataset.custom = 'true';
    } else {
      if (status) {
        status.textContent = 'Som padrão';
        status.removeAttribute('title');
      }
      if (remove) remove.hidden = true;
      delete row.dataset.custom;
    }
  });
}

function previewSound(key) {
  const file = SoundStore.defaults[key];
  if (!file) return;
  const source = SoundStore.resolve(file, customSounds);
  if (soundPreviewAudio) {
    soundPreviewAudio.pause();
    soundPreviewAudio.currentTime = 0;
  }
  soundPreviewAudio = new Audio(source);
  soundPreviewAudio.volume = 0.35;
  soundPreviewAudio.play().catch(() => Toast.error('Não foi possível reproduzir este áudio'));
}

async function handleSoundInputChange(e) {
  const input = e.target.closest('[data-sound-input]');
  if (!input) return;
  const row = input.closest('[data-sound-row]');
  const key = row?.dataset.soundRow;
  const file = input.files?.[0];
  input.value = '';
  if (!file || !key || !SoundStore.defaults[key]) return;

  const validation = await SoundStore.validateFile(file);
  if (!validation.ok) {
    Toast.error(validation.message);
    return;
  }

  try {
    await SoundStore.put(key, file);
    setCustomSound(key, file, file.name);
    renderSoundSettings();
    Toast.success('Som atualizado');
    previewSound(key);
  } catch (err) {
    Logger.error('Falha ao salvar som:', err);
    Toast.error('Não foi possível salvar o áudio');
  }
}

async function handleSoundListClick(e) {
  const row = e.target.closest('[data-sound-row]');
  if (!row) return;
  const key = row.dataset.soundRow;
  if (!key || !SoundStore.defaults[key]) return;

  if (e.target.closest('[data-sound-preview]')) {
    previewSound(key);
    return;
  }

  if (e.target.closest('[data-sound-upload]')) {
    row.querySelector('[data-sound-input]')?.click();
    return;
  }

  const removeBtn = e.target.closest('[data-sound-remove]');
  if (!removeBtn) return;
  removeBtn.disabled = true;
  try {
    await SoundStore.remove(key);
    clearCustomSound(key);
    renderSoundSettings();
    Toast.success('Som padrão restaurado');
  } catch (err) {
    Logger.error('Falha ao remover som:', err);
    Toast.error('Não foi possível remover o áudio');
  } finally {
    removeBtn.disabled = false;
  }
}

// ============================================
// Descoberta de salas na rede local
// ============================================
function startDiscovery() {
  if (!elements.roomsList) return;
  refreshDiscovery();
  discovery.timer = window.setInterval(() => {
    if (document.hidden || discovery.inFlight) return;
    refreshDiscovery();
  }, 2500);

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) refreshDiscovery();
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) refreshDiscovery();
  });
}

async function refreshDiscovery(options = {}) {
  if (discovery.inFlight) return;
  discovery.inFlight = true;
  discovery.lastFetchAt = Date.now();
  if (options.manual && elements.refreshRoomsBtn) {
    elements.refreshRoomsBtn.setAttribute('aria-busy', 'true');
  }

  try {
    const data = await API.get('/api/discovery/rooms.php');
    if (!data || data.success !== true) throw new Error('Resposta inválida da descoberta');

    discovery.failures = 0;
    discovery.loading = false;
    const network = data.network && typeof data.network === 'object' ? data.network : null;

    if (!network || network.state !== 'available' || !network.host) {
      discovery.network = network || { state: 'unavailable', error: 'Descoberta indisponível' };
      discovery.rooms = [];
      renderDiscovery();
      return;
    }

    discovery.network = network;
    const seen = new Set();
    const rooms = [];
    for (const raw of Array.isArray(data.rooms) ? data.rooms : []) {
      const room = normalizeDiscoveredRoom(raw, network);
      if (!room || seen.has(room.code)) continue;
      seen.add(room.code);
      rooms.push(room);
    }
    rooms.sort((a, b) => a.name.localeCompare(b.name, 'pt-BR') || a.code.localeCompare(b.code));
    discovery.rooms = rooms;
    renderDiscovery();
  } catch (error) {
    discovery.failures += 1;
    Logger.warn('Falha ao atualizar salas da rede:', error);
    // Um erro isolado pode ser um reload do daemon; so limpa depois de duas
    // tentativas para a lista nao piscar.
    if (discovery.failures >= 2) {
      discovery.loading = false;
      discovery.network = { state: 'unavailable', error: 'Não foi possível consultar a descoberta local' };
      discovery.rooms = [];
      renderDiscovery();
    }
  } finally {
    discovery.inFlight = false;
    elements.refreshRoomsBtn?.removeAttribute('aria-busy');
  }
}

function normalizeDiscoveredRoom(raw, network) {
  if (!raw || typeof raw !== 'object') return null;
  const code = String(raw.code || '').toUpperCase();
  const decoded = RoomCode.decode(code);
  const host = String(raw.host || '');
  const port = Number(raw.port || 0);
  const id = Number(raw.id || 0);
  const participants = Number(raw.participants || 0);
  const maxParticipants = Number(raw.maxParticipants || 0);
  const name = String(raw.name || '').replace(/[\u0000-\u001f\u007f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 100);

  if (!decoded || decoded.host !== host || decoded.port !== port) return null;
  if (!RoomCode.isShareableIpv4(decoded.host)) return null;
  if (!Number.isInteger(id) || id <= 0) return null;
  if (!Number.isInteger(maxParticipants) || maxParticipants < 2 || maxParticipants > 10) return null;
  if (!Number.isInteger(participants) || participants < 0 || participants > maxParticipants) return null;
  if (!name) return null;

  return {
    id,
    code,
    name,
    host: decoded.host,
    port: decoded.port,
    participants,
    maxParticipants
  };
}

function renderDiscovery() {
  if (!elements.roomsList || !elements.discoveryMeta) return;

  const network = discovery.network;
  const online = !!network && network.state === 'available';
  const count = discovery.rooms.length;
  const searching = discovery.loading || network?.state === 'starting';

  let state = 'loading';
  let metaText = 'Procurando salas na rede local…';
  let emptyTitle = 'Nenhuma sala por aqui';
  let emptyDetail = 'Crie uma sala neste computador ou peça o código a alguém na mesma rede.';

  if (!searching && !online) {
    state = 'offline';
    metaText = network?.error || 'Descoberta indisponível nesta rede';
    emptyTitle = 'Sem salas para mostrar';
    emptyDetail = 'A descoberta não está disponível nesta rede. Entre com um código de convite.';
  } else if (!searching && online) {
    state = 'online';
    metaText = 'Buscando na rede local';
    if (count === 0) {
      emptyTitle = 'Nenhuma sala por aqui';
      emptyDetail = 'Crie uma sala neste computador ou peça o código a alguém na mesma rede.';
    }
  }

  elements.discoveryMeta.dataset.state = state;
  setText(elements.discoveryMetaText, metaText);
  elements.discoveryMetaText.title = metaText;
  if (elements.discoveryCount) {
    elements.discoveryCount.hidden = count === 0;
    elements.discoveryCount.textContent = count === 1 ? '1 sala' : count + ' salas';
  }
  setText(elements.roomsEmptyTitle, emptyTitle);
  setText(elements.roomsEmptyDetail, emptyDetail);
  if (elements.roomsEmpty) elements.roomsEmpty.hidden = count > 0;
  if (elements.activeRooms) elements.activeRooms.classList.toggle('is-empty', count === 0);

  // O polling nao deve recriar a lista a cada 2,5 s: isso tiraria o foco do
  // teclado e faria leitores de tela repetirem as mesmas salas.
  const signature = discovery.rooms
    .map((room) => [room.id, room.code, room.name, room.participants, room.maxParticipants].join('\u0001'))
    .join('\u0002');
  if (signature !== discovery.renderedSignature) {
    const focusedCode = document.activeElement?.closest?.('[data-room-code]')?.dataset.roomCode;
    discovery.renderedSignature = signature;
    elements.roomsList.replaceChildren(...discovery.rooms.map(createRoomItem));
    if (focusedCode) {
      const restored = Array.from(elements.roomsList.querySelectorAll('[data-room-code]'))
        .find((button) => button.dataset.roomCode === focusedCode);
      if (restored) restored.focus({ preventScroll: true });
    }
  }
}

function setText(element, value) {
  if (element && element.textContent !== value) element.textContent = value;
}


function createRoomItem(room) {
  const item = document.createElement('div');
  item.className = 'room-item';
  item.setAttribute('role', 'listitem');

  const main = document.createElement('div');
  main.className = 'room-item-main';

  const title = document.createElement('div');
  title.className = 'room-item-name';
  const heading = document.createElement('h3');
  heading.textContent = room.name;
  heading.title = room.name;
  title.appendChild(heading);

  const meta = document.createElement('div');
  meta.className = 'room-item-meta';
  const code = document.createElement('span');
  code.className = 'room-item-tag';
  code.textContent = room.code;
  const count = document.createElement('span');
  count.className = 'room-item-count';
  count.appendChild(document.createTextNode(room.participants + ' de ' + room.maxParticipants));
  const separator = document.createElement('span');
  separator.className = 'room-item-sep';
  separator.setAttribute('aria-hidden', 'true');
  separator.textContent = '·';
  meta.append(code, separator, count);
  main.append(title, meta);

  const full = room.participants >= room.maxParticipants;
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'btn btn-secondary btn-sm room-item-join';
  button.dataset.roomCode = room.code;
  button.disabled = full;
  button.textContent = full ? 'Cheia' : 'Entrar';
  button.setAttribute('aria-label', full ? 'Sala cheia: ' + room.name : 'Entrar na sala ' + room.name);
  if (full) item.classList.add('is-full');

  item.append(main, button);
  return item;
}

async function joinDiscoveredRoom(code) {
  const room = discovery.rooms.find((candidate) => candidate.code === code);
  if (!room) {
    Toast.error('Sala não encontrada na rede');
    refreshDiscovery();
    return;
  }

  const decoded = RoomCode.decode(code);
  if (!decoded || decoded.host !== room.host) {
    Toast.error('Anúncio de sala inválido');
    refreshDiscovery();
    return;
  }

  const button = Array.from(elements.roomsList.querySelectorAll('[data-room-code]'))
    .find((candidate) => candidate.dataset.roomCode === code);
  if (button) {
    button.disabled = true;
    button.textContent = 'Entrando…';
  }

  try {
    const check = await API.post('/api/discovery/check.php', { code });
    if (check.roomFound === false) {
      discovery.rooms = discovery.rooms.filter((candidate) => candidate.code !== code);
      renderDiscovery();
      throw new Error('A sala foi encerrada');
    }
    if (check.available !== true) {
      throw new Error(check.message || 'Host indisponível no momento');
    }
    if (check.roomFound !== true) {
      throw new Error(check.message || 'Não foi possível confirmar a sala no host');
    }
    if (check.canJoin !== true) {
      Toast.error('A sala está cheia. Tente outra.');
      if (button) {
        button.disabled = false;
        button.textContent = 'Entrar';
      }
      refreshDiscovery();
      return;
    }
    await navigateToEncodedRoom(decoded, code);
  } catch (error) {
    Logger.error('Falha ao entrar em sala descoberta:', error);
    Toast.error(error.message || 'Não foi possível entrar na sala');
    if (button) {
      button.disabled = false;
      button.textContent = 'Entrar';
    }
    refreshDiscovery();
  }
}

async function navigateToEncodedRoom(decoded, code) {
  const canonical = RoomCode.decode(code);
  if (!canonical || !decoded || canonical.host !== decoded.host) {
    throw new Error('Código de sala inválido');
  }

  const displayName = clampDisplayName(elements.displayName.value.trim() || state.displayName || 'Jogador');
  const avatar = await avatarForInvitation();
  const hash = inviteHandoffHash('', displayName, avatar);
  window.location.href = RoomCode.joinUrl(canonical) + (hash ? '#' + hash : '');
}

// ============================================
// Room Actions
// ============================================
async function createRoom() {
  const name = elements.roomName.value.trim() || 'Minha Sala';
  const maxParticipants = parseInt(elements.maxParticipants.value) || 8;
  
  setButtonBusy(elements.createRoomBtn, 'Criando...');
  
  try {
    const response = await API.post('/api/rooms/create.php', {
      name,
      max_participants: maxParticipants,
      settings: {
        autoMute: state.preferences.autoMute,
        autoVideo: state.preferences.autoVideo
      }
    });
    
    if (response.success) {
      Toast.success('Sala criada');
      window.location.href = `${API.baseUrl}/room.php?code=${response.room.invite_code}`;
    } else {
      throw new Error(response.error || 'Não foi possível criar a sala');
    }
  } catch (e) {
    Logger.error('Create room failed:', e);
    Toast.error(e.message || 'Não foi possível criar a sala');
  } finally {
    setButtonBusy(elements.createRoomBtn, null);
  }
}

// Botoes com icone: o estado de carregamento troca so o rotulo, para o
// SVG continuar no lugar quando o texto original precisa voltar.
const buttonOriginals = new WeakMap();

function setButtonBusy(button, label) {
  if (!button) return;
  if (label === null) {
    const original = buttonOriginals.get(button);
    buttonOriginals.delete(button);
    button.disabled = false;
    if (original) button.innerHTML = original;
    return;
  }
  if (!buttonOriginals.has(button)) buttonOriginals.set(button, button.innerHTML);
  button.disabled = true;
  button.innerHTML = '';
  const spinner = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  spinner.setAttribute('class', 'spinner');
  spinner.setAttribute('viewBox', '0 0 24 24');
  spinner.setAttribute('fill', 'none');
  spinner.setAttribute('stroke', 'currentColor');
  spinner.setAttribute('stroke-width', '2');
  spinner.style.animation = 'spin 1s linear infinite';
  spinner.innerHTML = '<circle cx="12" cy="12" r="10" stroke-opacity="0.25"/><path d="M12 2a10 10 0 0 1 10 10" stroke-linecap="round"/>';
  button.append(spinner, document.createTextNode(label));
}

/**
 * Apaga tudo o que foi salvo sobre este navegador: preferências no servidor,
 * localStorage e cookies. Volta ao estado de primeiro acesso.
 */
async function resetUserData() {
  if (!window.confirm('Apagar seus dados salvos? Não dá para desfazer.')) return;
  avatarUploadRevision++;

  const botao = elements.resetDataBtn;
  if (botao) botao.disabled = true;

  try {
    await API.post('/api/reset.php', {});
  } catch (e) {
    // Mesmo se o servidor falhar, limpa o lado do navegador
    Logger.warn('Reset no servidor falhou:', e);
  }

  Storage.clear();
  await Promise.all(
    Object.keys(SoundStore.defaults).map(key => SoundStore.remove(key).catch(() => {}))
  );

  // Cookies do app (sessão e chave de preferências)
  for (const nome of ['gaming_calls_session', 'grape_pref']) {
    document.cookie = `${nome}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/`;
  }

  Toast.success('Dados apagados. Recarregando...');
  setTimeout(() => window.location.reload(), 700);
}

// Código ou link? Um link leva para o host da sala; um código novo carrega o
// IPv4 do host. Códigos antigos de 8 caracteres continuam locais.
function resolveInviteInput(raw) {
  const value = raw.trim();
  if (!value) return { type: 'empty' };

  const looksLikeAddress = /^https?:\/\//i.test(value)
    || (/[./:]/.test(value) && /^[a-z0-9.-]+(?::\d+)?(?:\/|$)/i.test(value));
  if (!looksLikeAddress) {
    return { type: 'code', value: value.toUpperCase().replace(/[^A-Z0-9]/g, '') };
  }

  const candidate = /^https?:\/\//i.test(value) ? value : `https://${value}`;
  try {
    const url = new URL(candidate);
    if (!/^https?:$/.test(url.protocol)) return { type: 'invalid' };
    return { type: 'url', value: url.href };
  } catch {
    return { type: 'invalid' };
  }
}

async function avatarForInvitation() {
  const raw = typeof state.avatar === 'string'
    ? state.avatar
    : state.avatar?.type === 'custom'
      ? state.avatar.data
      : state.avatar
        ? JSON.stringify(state.avatar)
        : '';
  if (!raw || raw.length <= 200 * 1024) return raw;
  if (!raw.startsWith('data:image/')) return '';

  const reduced = await Utils.shrinkImageDataUrl(raw);
  if (!reduced) throw new Error('Não foi possível preparar sua foto para o convite');
  state.avatar = { type: 'custom', data: reduced };
  saveProfileToStorage();
  return reduced;
}

function inviteHandoffHash(currentHash, displayName, avatar) {
  const params = new URLSearchParams(currentHash || '');
  if (displayName) params.set('name', displayName);
  if (location.hostname === 'localhost' || location.hostname === '127.0.0.1') {
    params.set('home', location.origin + '/');
  }
  params.delete('avatar');
  if (avatar) params.set('avatar', avatar);
  return params.toString();
}

async function joinRoom() {
  const target = resolveInviteInput(elements.inviteCode.value);
  const displayName = clampDisplayName(elements.displayName.value.trim() || state.displayName || 'Jogador');

  if (target.type === 'empty') {
    Toast.error('Digite o código da sala');
    return;
  }
  if (target.type === 'invalid') {
    Toast.error('Link do convite inválido');
    return;
  }

  if (target.type === 'url') {
    try {
      const destination = new URL(target.value);
      const avatar = await avatarForInvitation();
      destination.hash = inviteHandoffHash(destination.hash.slice(1), displayName, avatar);
      window.location.href = destination.href;
    } catch (e) {
      Logger.error('Invite handoff failed:', e);
      Toast.error(e.message || 'Não foi possível abrir o convite');
    }
    return;
  }

  const inviteCode = target.value;
  if (!inviteCode) {
    Toast.error('Digite o código da sala');
    return;
  }

  // Codigos novos carregam o IPv4 do host. Navegar direto para a origem da
  // sala evita consultar o banco local (que pertence a outro computador).
  const remoteRoom = RoomCode.decode(inviteCode);
  if (remoteRoom) {
    try {
      // Mesmo caminho usado pela lista: resolve o host anunciado e entrega
      // nome/avatar pelo hash, sem consultar o banco local.
      await navigateToEncodedRoom(remoteRoom, inviteCode);
    } catch (e) {
      Logger.error('Invite handoff failed:', e);
      Toast.error(e.message || 'Não foi possível abrir o convite');
    }
    return;
  }
  
  setButtonBusy(elements.joinRoomBtn, 'Entrando...');
  
  try {
    // Sempre envia a foto como data URL (o mesmo formato que o servidor e a
    // sala entendem). O JSON do avatar era gravado como texto e podia chegar
    // ao participante sem a imagem, principalmente depois de sair e voltar.
    const avatarPayload = await avatarForInvitation();
    const response = await API.post('/api/rooms/join.php', {
      invite_code: inviteCode,
      display_name: displayName,
      avatar_data: avatarPayload || null
    });
    
    if (response.success) {
      Toast.success('Você entrou na sala');
      window.location.href = `${API.baseUrl}/room.php?code=${inviteCode}`;
    } else if (response.locked) {
      throw new Error('A sala está trancada');
    } else {
      throw new Error(response.error || 'Não foi possível entrar na sala');
    }
  } catch (e) {
    Logger.error('Join room failed:', e);
    const message = e.message || 'Não foi possível entrar na sala';
    Toast.error(message);
  } finally {
    setButtonBusy(elements.joinRoomBtn, null);
  }
}

// ============================================
// Initialize
// ============================================
// Make sure utils are available globally for inline scripts
window.GamingCalls = { Logger, Toast, Storage, API, Devices, Utils };