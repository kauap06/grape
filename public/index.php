<?php
/**
 * Gaming Calls Platform - Home Page
 * Entry point for the application
 */

require_once __DIR__ . '/../vendor/autoload.php';

use GamingCalls\Config\Config;
use GamingCalls\Session\SessionManager;
use GamingCalls\Support\Url;
use GamingCalls\Support\Security;
use GamingCalls\Support\Preferences;

Config::load(__DIR__ . '/../config/config.php');
SessionManager::start();

// CSP com nonce (o bloco APP_CONFIG embutido precisa do nonce)
Security::sendHeaders();

// Get user preferences from session/localStorage will be handled by JS
$displayName = SessionManager::getDisplayName() ?? '';
$avatar = SessionManager::getAvatar() ?? '';
$csrfToken = SessionManager::getCsrfToken();
$cspNonce = Security::nonce();
$baseUrl = Url::basePath();
$wsUrl = Url::websocket((int) Config::get('websocket.port', 8182));

// Preferencias salvas no banco para este navegador (fallback do localStorage)
Preferences::key();
$prefsJson = json_encode(
    (object) Preferences::load(),
    JSON_UNESCAPED_UNICODE | JSON_HEX_TAG | JSON_HEX_AMP | JSON_HEX_APOS | JSON_HEX_QUOT
) ?: '{}';

// Versao exibida no rodape da barra lateral e na assinatura discreta da build.
$version = (string) Config::get('app.version', '1.4.0');

// Destino do botao de feedback: sempre o repositorio oficial.
$githubIssuesUrl = 'https://github.com/kauap06/grape/issues';

// Preferencias de video salvas (mesma chave usada pela sala) para os ajustes rapidos.
?>
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<meta name="description" content="Grape — conversas com voz, vídeo e transmissão de tela">
<meta name="theme-color" content="#0a090e">
<link rel="icon" type="image/png" sizes="32x32" href="<?= Url::asset('assets/img/logo-grape-32.png') ?>">
<link rel="preload" href="<?= $baseUrl ?>/assets/fonts/plus-jakarta-sans-latin.woff2" as="font" type="font/woff2" crossorigin>
<title>Grape</title>
<link rel="stylesheet" href="<?= Url::asset('assets/css/main.css') ?>">
<link rel="stylesheet" href="<?= Url::asset('assets/css/theme.css') ?>">
<link rel="stylesheet" href="<?= Url::asset('assets/css/home.css') ?>">
</head>
<body class="theme-grape page-home">
<div class="app-container">
<aside class="sidebar" aria-label="Navegação do Grape">
  <div class="sidebar-brand">
    <img class="sidebar-mark" src="<?= Url::asset('assets/img/logo-grape.png') ?>" width="44" height="43" alt="" decoding="async" fetchpriority="high">
    <span class="sidebar-wordmark">grape</span>
  </div>

  <nav class="sidebar-nav">
    <a class="side-link is-active" href="<?= $baseUrl ?>/index.php" aria-current="page">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 10.5 12 3l9 7.5"/><path d="M5.5 9.5V20h13V9.5"/><path d="M9.5 20v-5.5h5V20"/></svg>
      <span>Início</span>
    </a>
    <button type="button" class="side-link" id="settings-btn">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 14.5a1.7 1.7 0 0 0 .34 1.88l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.88-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.88.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.88 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.56-1.11 1.7 1.7 0 0 0-.34-1.88l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.88.34H9a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.88-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.88V9a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1.03z"/></svg>
      <span>Configurações</span>
    </button>
    <button type="button" class="side-link" id="sounds-btn">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>
      <span>Sons</span>
    </button>
    <a class="side-link" href="<?= htmlspecialchars($githubIssuesUrl) ?>" target="_blank" rel="noopener noreferrer">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 16v-4"/><path d="M12 8h.01"/></svg>
      <span>Sobre</span>
    </a>
  </nav>

  <div class="sidebar-foot">
    <span class="sidebar-version">v<?= htmlspecialchars($version) ?></span>
  </div>
</aside>

<main class="workspace" id="main">
  <h1 class="sr-only">Grape</h1>
  <div class="workspace-grid">

    <!-- Coluna esquerda: identidade, salas e feedback -->
    <div class="ws-col ws-col--primary">

      <!-- Perfil -->
      <section class="panel profile-panel" aria-labelledby="profile-title">
        <h2 class="sr-only" id="profile-title">Perfil</h2>
        <div class="identity">
          <button type="button" class="avatar-preview" id="avatar-preview" aria-label="Trocar foto do perfil" title="Trocar foto">
            <span id="avatar-initials"><?= $displayName ? strtoupper($displayName[0]) : '?' ?></span>
          </button>
          <div class="identity-fields">
            <div class="field">
              <label for="display-name" class="field-label">Seu nome</label>
              <div class="field-row">
                <input
                  type="text"
                  id="display-name"
                  class="form-input"
                  placeholder="Seu nome"
                  value="<?= htmlspecialchars($displayName) ?>"
                  maxlength="20"
                  autocomplete="nickname"
                >
                <button type="button" class="icon-btn" id="save-profile-btn" aria-label="Salvar nome" title="Salvar nome">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5 9.5 17 19 7.5"/></svg>
                </button>
              </div>
            </div>
            <div class="identity-actions">
              <input type="file" id="avatar-upload" accept="image/*" hidden>
              <button type="button" class="btn btn-secondary btn-sm avatar-upload-btn" id="custom-avatar-btn">
                <span class="avatar-upload-icon" aria-hidden="true"></span>
                <span id="avatar-btn-label"><?= $avatar ? 'Trocar foto' : 'Escolher foto' ?></span>
              </button>
              <button type="button" class="link-btn" id="remove-avatar-btn"<?= $avatar ? '' : ' hidden' ?>>Remover foto</button>
            </div>
          </div>
        </div>

        <div class="profile-preferences" role="group" aria-label="Preferências">
          <label class="preference-item" for="auto-mute">
            <input type="checkbox" id="auto-mute" checked>
            <span class="preference-copy">
              <span>Mudo ao entrar</span>
              <small>Microfone desligado</small>
            </span>
          </label>
          <label class="preference-switch" for="compact-mode">
            <input type="checkbox" id="compact-mode" role="switch">
            <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
            <span class="switch-label">
              Modo compacto
              <small>Sem animações</small>
            </span>
          </label>
        </div>
      </section>

      <!-- Criar e entrar em salas -->
      <section class="panel rooms-panel" aria-label="Salas">
        <h2 class="sr-only">Salas</h2>

        <div class="room-action" id="create-room-section">
          <div class="action-head">
            <span class="action-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5.5v13M5.5 12h13"/></svg>
            </span>
            <div class="action-copy">
              <h3>Criar uma sala</h3>
              <p>Comece uma chamada e convide quem estiver com você.</p>
            </div>
          </div>
          <div class="create-fields">
            <div class="form-group">
              <label for="room-name" class="field-label">Nome da sala</label>
              <input type="text" id="room-name" class="form-input" placeholder="Ex.: Sala do time" maxlength="100" autocomplete="off">
            </div>
            <div class="form-group">
              <label for="max-participants" class="field-label">Máx. pessoas</label>
              <input type="number" id="max-participants" class="form-input" value="8" min="2" max="10" title="Máximo de participantes">
            </div>
          </div>
          <button type="button" class="btn btn-primary create-btn" id="create-room-btn">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 5.5v13l11-6.5z"/></svg>
            <span class="btn-label">Criar sala</span>
          </button>
        </div>

        <div class="action-divider" role="presentation"><span>ou entre em uma que já existe</span></div>

        <div class="room-action" id="join-room-section">
          <div class="action-head">
            <span class="action-icon action-icon--quiet" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13.5a4.2 4.2 0 0 0 6.2.4l2.6-2.6a4.2 4.2 0 0 0-6-6l-1.5 1.5"/><path d="M14 10.5a4.2 4.2 0 0 0-6.2-.4L5.2 12.7a4.2 4.2 0 0 0 6 6l1.5-1.5"/></svg>
            </span>
            <div class="action-copy">
              <h3>Entrar em uma sala</h3>
              <p>Use o código ou o link que você recebeu.</p>
            </div>
          </div>
          <div class="join-row">
            <label for="invite-code" class="sr-only">Código ou link do convite</label>
            <div class="field-control has-icon ic-hash">
              <input type="text" id="invite-code" class="form-input form-input-code" placeholder="Código ou link" maxlength="512" autocomplete="off" spellcheck="false">
            </div>
            <button type="button" class="btn btn-secondary" id="join-room-btn">
              <span class="btn-label">Entrar</span>
            </button>
          </div>
        </div>
      </section>

      <!-- Feedback -->
      <section class="panel feedback-panel" aria-labelledby="feedback-title">
        <div class="feedback-copy">
          <h2 class="feedback-title" id="feedback-title">Encontrou um problema?</h2>
          <p>Ajude a melhorar o Grape. Conte o que aconteceu.</p>
        </div>
        <a class="btn btn-secondary btn-sm github-btn" href="<?= htmlspecialchars($githubIssuesUrl) ?>" target="_blank" rel="noopener noreferrer" aria-label="Reportar no GitHub (abre em uma nova aba)">
          <svg class="github-mark" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" fill-rule="evenodd" d="M8 0C3.58 0 0 3.64 0 8.13c0 3.59 2.29 6.63 5.47 7.71.4.07.55-.17.55-.39 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.59 1.23.83.72 1.22 1.87.88 2.33.67.07-.53.28-.88.51-1.08-1.78-.2-3.64-.9-3.64-4.01 0-.89.31-1.61.83-2.18-.08-.2-.36-1.02.08-2.12 0 0 .67-.22 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.52.57.83 1.29.83 2.18 0 3.12-1.87 3.81-3.65 4.01.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8.13C16 3.64 12.42 0 8 0z"/></svg>
          Reportar no GitHub
          <svg class="ext-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6"/><path d="M20 4 11 13"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
        </a>
      </section>
    </div>

    <!-- Coluna direita: descoberta e ajustes -->
    <div class="ws-col ws-col--work">

      <section class="panel discover-panel" aria-labelledby="discovery-title">
        <div class="panel-head">
          <div class="panel-heading">
            <h2 class="panel-title" id="discovery-title">Salas disponíveis</h2>
            <p class="panel-sub">Descoberta automática na sua rede local, com o Radmin VPN em primeiro lugar.</p>
          </div>
          <div class="panel-actions">
            <span class="discovery-status" id="discovery-status" data-state="loading" aria-live="polite">
              <span class="discovery-dot" aria-hidden="true"></span>
              <span id="discovery-status-text">Procurando…</span>
            </span>
            <button type="button" class="btn btn-secondary btn-sm refresh-btn" id="refresh-rooms-btn" aria-label="Atualizar a lista de salas" title="Atualizar agora">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-.6 4"/><path d="M20 4.5V11h-6.5"/></svg>
              <span>Atualizar</span>
            </button>
          </div>
        </div>

        <div class="network-line" id="network-line" hidden>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="2"/><path d="M7.3 7.3a6.7 6.7 0 0 0 0 9.4M16.7 16.7a6.7 6.7 0 0 0 0-9.4M4.2 4.2a11 11 0 0 0 0 15.6M19.8 19.8a11 11 0 0 0 0-15.6"/></svg>
          <span id="network-line-text"></span>
        </div>

        <div class="active-rooms" id="active-rooms">
          <div class="rooms-empty" id="rooms-empty">
            <span class="rooms-empty-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>
            </span>
            <div class="rooms-empty-copy">
              <strong id="rooms-empty-title">Procurando salas próximas</strong>
              <p id="rooms-empty-detail">Quando alguém criar uma sala no Radmin VPN ou na mesma rede, ela aparece aqui.</p>
            </div>
          </div>
          <div class="rooms-list" id="rooms-list" role="list" aria-label="Salas ativas na rede"></div>
        </div>
      </section>

      <section class="panel quick-panel" aria-labelledby="quick-title">
        <div class="panel-head">
          <div class="panel-heading">
            <h2 class="panel-title" id="quick-title">Ajustes rápidos</h2>
            <p class="panel-sub">O que vale para as suas próximas chamadas.</p>
          </div>
          <button type="button" class="link-btn link-btn--arrow" id="settings-btn-quick">Todas as configurações</button>
        </div>
        <div class="quick-grid">
          <button type="button" class="quick-tile" id="quick-video" data-setting="video">
            <span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="6" width="13" height="12" rx="2.5"/><path d="m15.5 11 5-3v8l-5-3"/></svg></span>
            <span class="quick-copy">
              <span class="quick-label">Vídeo</span>
              <small class="quick-value" id="quick-video-value">Automático</small>
            </span>
          </button>
          <button type="button" class="quick-tile" id="quick-audio" data-setting="audio">
            <span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/><path d="M12 17.5V21"/></svg></span>
            <span class="quick-copy">
              <span class="quick-label">Áudio</span>
              <small class="quick-value" id="quick-audio-value">Microfone desligado</small>
            </span>
          </button>
          <button type="button" class="quick-tile" id="quick-screen" data-setting="screen">
            <span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="4" width="19" height="12.5" rx="2"/><path d="M9 20.5h6M12 16.5v4"/></svg></span>
            <span class="quick-copy">
              <span class="quick-label">Tela</span>
              <small class="quick-value" id="quick-screen-value">Compartilhamento</small>
            </span>
          </button>
          <button type="button" class="quick-tile" id="quick-interface" data-setting="interface">
            <span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h9M17 7h3"/><path d="M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/></svg></span>
            <span class="quick-copy">
              <span class="quick-label">Interface</span>
              <small class="quick-value" id="quick-interface-value">Modo normal</small>
            </span>
          </button>
        </div>
      </section>
    </div>
  </div>
</main>
</div>

        <!-- Settings Modal -->
        <div class="modal-overlay" id="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title">
            <div class="modal panel">
                <div class="modal-header">
                    <h2 id="settings-title">Configurações</h2>
                    <button class="modal-close" id="settings-close" aria-label="Fechar">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                </div>
                <div class="modal-body">
                    <div class="settings-section" id="devices-section">
                        <h3>Dispositivos</h3>
                        <div class="device-selectors">
                            <div class="form-group">
                                <label for="camera-select" class="form-label">Câmera</label>
                                <select id="camera-select" class="form-select"></select>
                            </div>
                            <div class="form-group">
                                <label for="mic-select" class="form-label">Microfone</label>
                                <select id="mic-select" class="form-select"></select>
                            </div>
                            <div class="form-group">
                                <label for="speaker-select" class="form-label">Alto-falante</label>
                                <select id="speaker-select" class="form-select"></select>
                            </div>
                        </div>
                        <button type="button" class="btn btn-secondary" id="test-media-btn">Testar dispositivos</button>
                    </div>

                    <div class="settings-section">
                        <h3>Vídeo</h3>
                        <div class="form-group">
                            <label for="video-quality" class="form-label">Resolução</label>
                            <select id="video-quality" class="form-select">
                                <option value="auto">Automático</option>
                                <option value="1080p">1080p</option>
                                <option value="720p">720p</option>
                                <option value="480p">480p</option>
                                <option value="360p">360p</option>
                            </select>
                        </div>
                        <div class="form-group">
                            <label for="max-bitrate" class="form-label">Taxa de bits máxima</label>
                            <input type="range" id="max-bitrate" class="form-range" min="500" max="5000" step="500" value="2500">
                            <span id="max-bitrate-value">2500 kbps</span>
                        </div>
                    </div>

                    <div class="settings-section">
                        <h3>Certificado HTTPS</h3>
                        <div class="ca-status" id="ca-status" data-state="checking">
                            <span class="ca-dot" aria-hidden="true"></span>
                            <div class="ca-status-text">
                                <strong id="ca-title">Verificando…</strong>
                                <small id="ca-detail"></small>
                            </div>
                            <button type="button" class="btn btn-secondary ca-check" id="ca-check-btn">Verificar</button>
                        </div>
                        <p class="settings-hint" id="ca-hint" hidden></p>
                        <div class="ca-paths" id="ca-paths" hidden>
                            <div>
                                <span>Certificado</span>
                                <code id="ca-cert-path"></code>
                            </div>
                            <div id="ca-installer-row" hidden>
                                <span>Instalador</span>
                                <code id="ca-installer-path"></code>
                            </div>
                        </div>
                    </div>

                    <div class="settings-section section-data">
                        <h3>Dados</h3>
                        <p class="settings-hint">Apaga perfil, preferências, dispositivos e sons personalizados salvos neste navegador. Não dá para desfazer.</p>
                        <button type="button" class="btn btn-danger" id="reset-data-btn">Apagar dados</button>
                    </div>
                </div>
                <div class="modal-footer">
                    <button type="button" class="btn btn-secondary" id="settings-cancel">Cancelar</button>
                    <button type="button" class="btn btn-primary" id="settings-save">Salvar</button>
                </div>
            </div>
        </div>

        <!-- Sounds Modal -->
        <div class="modal-overlay" id="sounds-modal" role="dialog" aria-modal="true" aria-labelledby="sounds-title">
            <div class="modal panel sounds-modal">
                <div class="modal-header">
                    <h2 id="sounds-title">Sons da sala</h2>
                    <button class="modal-close" id="sounds-close" aria-label="Fechar">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                </div>
                <div class="modal-body">
                    <p class="settings-hint">Personalize os avisos de entrada, saída, mute e desmute. Cada arquivo pode ter até 5 MB. As mudanças são aplicadas na hora; remover restaura o som padrão.</p>

                    <div class="sound-settings-list" id="sound-settings-list">
                        <div class="sound-row" data-sound-row="join">
                            <div class="sound-row-info">
                                <span class="sound-row-title">Entrar na sala</span>
                                <span class="sound-row-status" data-sound-status>Som padrão</span>
                            </div>
                            <div class="sound-row-actions">
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-preview>Ouvir</button>
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-upload>Escolher áudio</button>
                                <button type="button" class="btn btn-ghost btn-sm" data-sound-remove hidden>Remover</button>
                                <input type="file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac" data-sound-input hidden>
                            </div>
                        </div>
                        <div class="sound-row" data-sound-row="leave">
                            <div class="sound-row-info">
                                <span class="sound-row-title">Sair da sala</span>
                                <span class="sound-row-status" data-sound-status>Som padrão</span>
                            </div>
                            <div class="sound-row-actions">
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-preview>Ouvir</button>
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-upload>Escolher áudio</button>
                                <button type="button" class="btn btn-ghost btn-sm" data-sound-remove hidden>Remover</button>
                                <input type="file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac" data-sound-input hidden>
                            </div>
                        </div>
                        <div class="sound-row" data-sound-row="screen">
                            <div class="sound-row-info">
                                <span class="sound-row-title">Transmitir tela</span>
                                <span class="sound-row-status" data-sound-status>Som padrão</span>
                            </div>
                            <div class="sound-row-actions">
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-preview>Ouvir</button>
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-upload>Escolher áudio</button>
                                <button type="button" class="btn btn-ghost btn-sm" data-sound-remove hidden>Remover</button>
                                <input type="file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac" data-sound-input hidden>
                            </div>
                        </div>
                        <div class="sound-row" data-sound-row="mute">
                            <div class="sound-row-info">
                                <span class="sound-row-title">Mutar microfone</span>
                                <span class="sound-row-status" data-sound-status>Som padrão</span>
                            </div>
                            <div class="sound-row-actions">
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-preview>Ouvir</button>
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-upload>Escolher áudio</button>
                                <button type="button" class="btn btn-ghost btn-sm" data-sound-remove hidden>Remover</button>
                                <input type="file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac" data-sound-input hidden>
                            </div>
                        </div>
                        <div class="sound-row" data-sound-row="unmute">
                            <div class="sound-row-info">
                                <span class="sound-row-title">Desmutar microfone</span>
                                <span class="sound-row-status" data-sound-status>Som padrão</span>
                            </div>
                            <div class="sound-row-actions">
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-preview>Ouvir</button>
                                <button type="button" class="btn btn-secondary btn-sm" data-sound-upload>Escolher áudio</button>
                                <button type="button" class="btn btn-ghost btn-sm" data-sound-remove hidden>Remover</button>
                                <input type="file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac" data-sound-input hidden>
                            </div>
                        </div>
                    </div>
                </div>
                <div class="modal-footer">
                    <button type="button" class="btn btn-primary" id="sounds-done">Concluir</button>
                </div>
            </div>
        </div>

        <!-- Toast Container -->
        <div class="toast-container" id="toast-container"></div>

        <!-- Scripts -->
        <script nonce="<?= $cspNonce ?>">
            // Configuration passed to frontend
            window.APP_CONFIG = {
                baseUrl: '<?= $baseUrl ?>',
                wsUrl: '<?= $wsUrl ?>',
                csrfToken: '<?= $csrfToken ?>',
                preferences: <?= $prefsJson ?>,
                debug: <?= Config::get('app.debug') ? 'true' : 'false' ?>,
            };
        </script>
        <script type="module" src="<?= Url::asset('assets/js/home.js') ?>"></script>

        <div class="build-signature" aria-label="Build <?= htmlspecialchars($version) ?>">build <?= htmlspecialchars($version) ?></div>
    </body>
</html>
