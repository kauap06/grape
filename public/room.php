<?php
/**
 * Gaming Calls Platform - Call Room Page
 * Main calling interface
 */

require_once __DIR__ . '/../vendor/autoload.php';

use GamingCalls\Config\Config;
use GamingCalls\Session\SessionManager;
use GamingCalls\Support\Url;
use GamingCalls\Support\Security;
use GamingCalls\Support\Preferences;
use GamingCalls\Models\Room;

Config::load(__DIR__ . '/../config/config.php');
SessionManager::start();
Security::sendHeaders();

// Get invite code from URL
$inviteCode = isset($_GET['code']) ? strtoupper(trim($_GET['code'])) : '';

// Validate room exists
$room = null;
if ($inviteCode) {
    $room = Room::findByInviteCode($inviteCode);
}

if (!$room) {
    // Redirect to home with error
    header('Location: ' . Url::basePath() . '/?error=invalid_room');
    exit;
}

// Store room in session
SessionManager::setCurrentRoomId($room->id);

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

?>
<!DOCTYPE html>
<html lang="pt-BR">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <meta name="description" content="<?= htmlspecialchars($room->name) ?> - Grape">
    <title><?= htmlspecialchars($room->name) ?> - Grape</title>
    <link rel="preload" href="<?= $baseUrl ?>/assets/fonts/plus-jakarta-sans-latin.woff2" as="font" type="font/woff2" crossorigin>
    <link rel="stylesheet" href="<?= Url::asset('assets/css/main.css') ?>">
    <link rel="stylesheet" href="<?= Url::asset('assets/css/theme.css') ?>">
    <link rel="stylesheet" href="<?= Url::asset('assets/css/room.css') ?>">
    <link rel="icon" type="image/png" sizes="32x32" href="<?= Url::asset('assets/img/logo-grape-32.png') ?>">
    <meta name="theme-color" content="#0b0717">
</head>
<body class="theme-grape theme-room">
    <div class="deco" aria-hidden="true">
        <span class="blob blob-tl"></span>
        <span class="blob blob-tr"></span>
        <span class="blob blob-br"></span>
    </div>
    <div class="room" id="room">

        <!-- ============ Sidebar: chamada, participantes e chat ============ -->
        <aside class="side" id="side" aria-label="Chamada">
            <div class="side-brand" aria-hidden="true">
                <img src="<?= Url::asset('assets/img/logo-grape.png') ?>" width="34" height="33" alt="" decoding="async" fetchpriority="high">
                <span>grape</span>
            </div>
            <header class="side-head">
                <button class="icon-btn" id="leave-room-btn" aria-label="Sair da sala" title="Sair da sala">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 12H5M12 19l-7-7 7-7"/></svg>
                </button>
                <div class="call-info">
                    <div class="call-title-row">
                        <h1 class="call-name" id="room-name"><?= htmlspecialchars($room->name) ?></h1>
                    </div>
                    <div class="call-sub" id="connection-status">
                        <span class="status-dot connecting" id="status-dot"></span>
                        <span id="call-status-text">Conectando...</span>
                        <button type="button" class="room-code" id="room-code" title="Copiar código da sala" aria-label="Copiar código da sala">
                            <span id="room-code-text"><?= htmlspecialchars($room->inviteCode) ?></span>
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg>
                        </button>
                    </div>
                </div>
                <button class="icon-btn side-close" id="side-close" aria-label="Fechar painel">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                </button>
            </header>

            <div class="side-tabs" role="tablist" aria-label="Painel lateral">
                <button class="side-tab active" role="tab" id="tab-people" data-panel="people" aria-selected="true" aria-controls="panel-people">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/></svg>
                    <span>Membros (<span id="participant-count-value">0</span>)</span>
                </button>
                <button class="side-tab" role="tab" id="tab-chat" data-panel="chat" aria-selected="false" aria-controls="panel-chat">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>
                    <span>Bate-papo</span>
                </button>
            </div>

            <section class="side-panel" id="panel-people" role="tabpanel" aria-labelledby="tab-people">
                <button class="mute-all-btn" id="mute-all-btn" type="button" hidden>
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="1" y1="1" x2="23" y2="23"/><path d="M9 9v3a3 3 0 0 0 5.12 2.12M15 9.34V4a3 3 0 0 0-5.94-.6"/><path d="M17 16.95A7 7 0 0 1 5 12v-2m14 0v2a7 7 0 0 1-.11 1.23"/><line x1="12" y1="19" x2="12" y2="23"/></svg>
                    Silenciar todos
                </button>
                <ul class="people" id="participants-list"></ul>
            </section>

            <section class="side-panel" id="panel-chat" role="tabpanel" aria-labelledby="tab-chat" hidden>
                <div class="chat-messages" id="chat-messages"></div>
                <form class="chat-form" id="chat-form" autocomplete="off">
                    <textarea class="chat-input" id="chat-input" placeholder="Mensagem" maxlength="500" rows="1"></textarea>
                    <button type="submit" class="icon-btn chat-send" aria-label="Enviar">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/></svg>
                    </button>
                </form>
            </section>
        </aside>
        <div class="side-overlay" id="side-overlay"></div>

        <!-- ============ Palco: o que o participante selecionado transmite ============ -->
        <main class="stage-card" id="stage-card">
            <header class="stage-head">
                <button class="icon-btn side-toggle" id="side-toggle" aria-label="Membros" title="Membros">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/></svg>
                </button>

                <div class="viewing">
                    <div class="user-avatar" id="viewing-avatar"></div>
                    <span class="viewing-name" id="viewing-name">—</span>
                </div>

                <div class="view-tabs" id="view-tabs" role="tablist" aria-label="O que ver">
                    <button class="view-tab" role="tab" id="view-tab-camera" data-view="camera" aria-selected="true" aria-label="Vídeo">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M23 7l-7 5 7 5V7z"/><rect x="1" y="5" width="15" height="14" rx="2"/></svg>
                        <span class="view-tab-label">Vídeo</span>
                        <i class="live-pip" aria-hidden="true"></i>
                    </button>
                    <button class="view-tab" role="tab" id="view-tab-screen" data-view="screen" aria-selected="false" aria-label="Tela">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg>
                        <span class="view-tab-label">Tela</span>
                        <i class="live-pip" aria-hidden="true"></i>
                    </button>
                    <button class="view-tab" role="tab" id="view-tab-grid" data-view="grid" aria-selected="false" aria-label="Todos" title="Ver todos">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/></svg>
                        <span class="view-tab-label">Todos</span>
                    </button>
                    <!-- Aba do Várias telas: só existe depois que o usuário
                         adiciona a primeira tela extra ao workspace. -->
                    <div class="multi-tab-slot" id="multi-tab-slot" role="presentation" hidden>
                        <button class="view-tab" role="tab" id="view-tab-multi" data-view="multi" aria-selected="false" title="Várias telas" aria-label="Várias telas">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="9" height="16" rx="2"/><rect x="13" y="4" width="9" height="16" rx="2"/></svg>
                            <span class="view-tab-label">Várias telas</span>
                        </button>
                        <button type="button" class="multi-tab-close" id="multi-tab-close" aria-label="Fechar Várias telas" title="Fechar Várias telas">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                        </button>
                    </div>
                </div>

                <div class="stage-actions">
                    <button class="multi-btn" id="multi-btn" type="button" title="Ver várias telas ao mesmo tempo" aria-label="Ver várias telas ao mesmo tempo" aria-pressed="false" hidden>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="9" height="16" rx="2"/><rect x="13" y="4" width="9" height="16" rx="2"/></svg>
                    </button>
                    <button class="icon-btn" id="fullscreen-btn" aria-label="Tela cheia" title="Tela cheia (F)">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/></svg>
                    </button>
                </div>
            </header>

            <div class="stage" id="stage">
                <div class="pane" id="pane-camera" data-kind="camera">
                    <video id="video-camera" playsinline autoplay muted></video>
                    <div class="pane-empty" id="empty-camera"></div>
                    <span class="pane-tag">Vídeo</span>
                    <div class="pane-resize-corner" data-corner="nw" aria-hidden="true"></div>
                    <div class="pane-resize-corner" data-corner="ne" aria-hidden="true"></div>
                    <div class="pane-resize-corner" data-corner="sw" aria-hidden="true"></div>
                    <div class="pane-resize-corner" data-corner="se" aria-hidden="true"></div>
                    <button type="button" class="cam-close" data-action="hide-camera" aria-label="Ocultar câmera" title="Ocultar câmera">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                    </button>
                </div>
                <div class="pane" id="pane-screen" data-kind="screen">
                    <video id="video-screen" playsinline autoplay></video>
                    <div class="pane-empty" id="empty-screen"></div>
                    <span class="pane-tag">Tela</span>
                </div>

                <!-- Várias telas: grade dinâmica, no máximo quatro telas. -->
                <div class="multi-grid" id="multi-grid" aria-label="Várias telas"></div>
                <div class="multi-empty" id="multi-empty" hidden>
                    <strong>Nenhuma tela em Várias telas</strong>
                    <span>Use “Adicionar tela” para escolher uma transmissão.</span>
                </div>
                <span class="multi-add-wrap" id="multi-add-wrap" hidden>
                    <button class="multi-add" id="multi-add-btn" type="button" title="Adicionar tela" aria-label="Adicionar tela" aria-haspopup="dialog" aria-controls="multi-picker" aria-expanded="false">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                            <rect x="2.5" y="4" width="13" height="9.5" rx="2"/>
                            <path d="M6 18h4"/>
                            <line x1="19" y1="12" x2="19" y2="20"/>
                            <line x1="15" y1="16" x2="23" y2="16"/>
                        </svg>
                    </button>
                </span>
                <div class="multi-picker" id="multi-picker" role="dialog" aria-label="Adicionar tela" hidden>
                    <div class="multi-picker-panel" id="multi-picker-panel"></div>
                </div>
                <button type="button" class="cam-restore" id="cam-restore" data-action="show-camera" aria-label="Mostrar câmera" title="Mostrar câmera" hidden>
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M23 7l-7 5 7 5V7z"/><rect x="1" y="5" width="15" height="14" rx="2"/></svg>
                </button>
                <div class="stage-grid" id="stage-grid" aria-label="Membros"></div>
                <div class="stage-none" id="stage-none">
                    <p>Selecione um membro.</p>
                </div>
            </div>
        </main>

        <!-- ============ Controles ============ -->
        <footer class="dock" id="dock">
            <div class="dock-spacer"></div>

            <div class="dock-main">
                <div class="dock-pair">
                <button class="dock-btn" id="toggle-mic-btn" aria-label="Mutar microfone" title="Mutar microfone (M)" aria-pressed="false">
                    <svg class="ic-on" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>
                    <svg class="ic-off" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="1" y1="1" x2="23" y2="23"/><path d="M9 9v3a3 3 0 0 0 5.12 2.12M15 9.34V4a3 3 0 0 0-5.94-.6"/><path d="M17 16.95A7 7 0 0 1 5 12v-2m14 0v2a7 7 0 0 1-.11 1.23"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>
                </button>
                <button class="dock-caret" id="mic-device-btn" type="button" aria-label="Escolher microfone" title="Escolher microfone" aria-haspopup="menu" aria-expanded="false">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>
                </button>
                </div>
                <button class="dock-btn" id="toggle-deafen-btn" aria-label="Ensurdecer" title="Ensurdecer (D)" aria-pressed="false">
                    <svg class="ic-on" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 14v-2a9 9 0 0 1 18 0v2"/><path d="M21 15a2 2 0 0 1-2 2h-1a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1h3v3zM3 15a2 2 0 0 0 2 2h1a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1H3v3z"/></svg>
                    <svg class="ic-off" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 14v-2a9 9 0 0 1 14.5-7.1M21 12v2"/><path d="M21 15a2 2 0 0 1-2 2h-1a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1h3v3zM3 15a2 2 0 0 0 2 2h1a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1H3v3z"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                </button>
                <div class="dock-pair">
                <button class="dock-btn" id="toggle-camera-btn" aria-label="Ligar câmera" title="Ligar câmera (V)" aria-pressed="true">
                    <svg class="ic-on" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M23 7l-7 5 7 5V7z"/><rect x="1" y="5" width="15" height="14" rx="2"/></svg>
                    <svg class="ic-off" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 16v1a2 2 0 0 1-2 2H3a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h2m5.66 0H14a2 2 0 0 1 2 2v3.34l1 1L23 7v10"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                </button>
                <button class="dock-caret" id="camera-device-btn" type="button" aria-label="Escolher câmera" title="Escolher câmera" aria-haspopup="menu" aria-expanded="false">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>
                </button>
                </div>
                <div class="dock-pair dock-screen-pair">
                    <button class="dock-btn" id="toggle-screen-btn" aria-label="Iniciar transmissão" title="Iniciar transmissão" aria-pressed="false">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/><path d="M12 13V8M9.5 10.5L12 8l2.5 2.5"/></svg>
                    </button>
                    <button class="dock-caret" id="switch-screen-btn" type="button" aria-label="Trocar transmissão" title="Trocar transmissão" hidden>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>
                    </button>
                </div>
                <button class="dock-btn dock-leave" id="leave-call-btn" aria-label="Sair da sala" title="Sair da sala">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.68 13.31a16 16 0 0 0 3.41 2.6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7 2 2 0 0 1 1.72 2v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.42 19.42 0 0 1-3.33-2.67m-2.67-3.34a19.79 19.79 0 0 1-3.07-8.63A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91"/><line x1="23" y1="1" x2="1" y2="23"/></svg>
                </button>
            </div>

            <div class="dock-side">
                <button class="dock-btn dock-ghost" id="toggle-notif-btn" aria-label="Silenciar notificações" title="Silenciar notificações" aria-pressed="false">
                    <svg class="ic-on" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.73 21a2 2 0 0 1-3.46 0"/></svg>
                    <svg class="ic-off" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13.73 21a2 2 0 0 1-3.46 0"/><path d="M18.63 13A17.89 17.89 0 0 1 18 8"/><path d="M6.26 6.26A5.86 5.86 0 0 0 6 8c0 7-3 9-3 9h14"/><path d="M18 8a6 6 0 0 0-9.33-5"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
                </button>
                <button class="dock-btn dock-ghost" id="layout-btn" aria-label="Lado a lado" title="Lado a lado" aria-pressed="false">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/></svg>
                </button>

                <button class="dock-btn dock-ghost" id="call-settings-btn" aria-label="Configurações" title="Configurações">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
                </button>
            </div>
        </footer>

        <!-- Menu "..." de participante -->
        <div class="menu" id="person-menu" role="menu" hidden></div>

        <!-- Seletor rápido de microfone/câmera -->
        <div class="menu device-menu" id="device-menu" role="menu" hidden></div>

        <!-- Áudio dos participantes (toca mesmo sem ver a aba deles) -->
        <div id="audio-sink" hidden></div>

        <!-- Settings Modal -->
        <div class="modal-overlay" id="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title">
            <div class="modal panel settings-modal">
                <div class="modal-header">
                    <h2 id="settings-title">Configurações</h2>
                    <button class="modal-close" id="settings-close" aria-label="Fechar">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                </div>

                <div class="settings-tabs" role="tablist" aria-label="Seções das configurações">
                    <button type="button" class="settings-tab active" role="tab" id="settings-tab-profile" data-tab="profile" aria-selected="true" aria-controls="settings-panel-profile">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>
                        <span>Perfil</span>
                    </button>
                    <button type="button" class="settings-tab" role="tab" id="settings-tab-devices" data-tab="devices" aria-selected="false" aria-controls="settings-panel-devices">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/></svg>
                        <span>Áudio e vídeo</span>
                    </button>
                    <button type="button" class="settings-tab" role="tab" id="settings-tab-stream" data-tab="stream" aria-selected="false" aria-controls="settings-panel-stream">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg>
                        <span>Vídeo</span>
                    </button>
                </div>

                <div class="modal-body settings-body">
                    <!-- Perfil -->
                    <section class="settings-panel active" id="settings-panel-profile" role="tabpanel" aria-labelledby="settings-tab-profile" data-panel="profile">
                        <div class="profile-card">
                            <div class="profile-avatar" id="profile-avatar-preview" aria-hidden="true"></div>
                            <div class="profile-fields">
                                <label for="profile-name" class="form-label">Nome</label>
                                <input type="text" id="profile-name" class="settings-input" maxlength="20" autocomplete="off" placeholder="Seu nome">
                                <span class="field-hint"><span id="profile-name-count">0</span>/20</span>
                            </div>
                        </div>

                        <div class="settings-group">
                            <span class="form-label">Foto</span>
                            <div class="photo-actions">
                                <input type="file" id="profile-photo-input" accept="image/*" hidden>
                                <button type="button" class="avatar-upload-btn" id="profile-photo-btn">
                                    <span class="avatar-upload-icon" aria-hidden="true"></span>
                                    Enviar foto
                                </button>
                                <button type="button" class="btn btn-ghost btn-sm" id="profile-photo-remove" hidden>Remover foto</button>
                            </div>
                            <p class="field-hint">Até 5 MB. A mudança aparece para todos ao salvar.</p>
                        </div>

                        <div class="settings-group">
                            <span class="form-label">Interface</span>
                            <label class="preference-switch" for="room-compact-mode">
                                <input type="checkbox" id="room-compact-mode" role="switch">
                                <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
                                <span class="switch-label">
                                    Modo compacto
                                    <small>Visual minimalista, sem animações</small>
                                </span>
                            </label>
                        </div>
                    </section>

                    <!-- Áudio e vídeo -->
                    <section class="settings-panel" id="settings-panel-devices" role="tabpanel" aria-labelledby="settings-tab-devices" data-panel="devices" hidden>
                        <div class="settings-group">
                            <div class="device-list-head">
                                <span class="form-label">Dispositivos disponíveis</span>
                                <button type="button" class="btn btn-ghost btn-sm" id="room-devices-refresh-btn">Atualizar</button>
                            </div>
                            <p class="settings-hint" id="room-devices-summary" aria-live="polite">Procurando dispositivos…</p>
                            <div class="device-permission" id="room-device-permission-row" hidden>
                                <p>Permita o acesso à câmera e ao microfone para ver os nomes completos dos aparelhos.</p>
                                <button type="button" class="btn btn-secondary btn-sm" id="room-device-permission-btn">Permitir acesso</button>
                            </div>
                            <div class="device-list-panel" id="room-device-list" aria-live="polite"></div>
                            <p class="settings-hint">A lista é atualizada automaticamente quando você conecta ou desconecta um dispositivo.</p>
                        </div>
                        <div class="settings-group">
                            <label for="camera-select" class="form-label">Câmera</label>
                            <select id="camera-select" class="form-select"></select>
                        </div>
                        <div class="settings-group">
                            <label for="mic-select" class="form-label">Microfone</label>
                            <select id="mic-select" class="form-select"></select>
                        </div>
                        <div class="settings-group">
                            <label for="speaker-select" class="form-label">Alto-falante</label>
                            <select id="speaker-select" class="form-select"></select>
                        </div>
                        <div class="settings-group">
                            <span class="form-label">Áudio</span>
                            <div class="switch-list">
                                <label class="switch-row">
                                    <span class="switch-text"><strong>Supressão de ruído</strong><small>Reduz ruídos de fundo.</small></span>
                                    <input type="checkbox" id="noise-suppression" class="switch" checked>
                                </label>
                                <label class="switch-row">
                                    <span class="switch-text"><strong>Cancelamento de eco</strong><small>Evita eco do alto-falante.</small></span>
                                    <input type="checkbox" id="echo-cancellation" class="switch" checked>
                                </label>
                            </div>
                        </div>
                    </section>

                    <!-- Transmissão -->
                    <section class="settings-panel" id="settings-panel-stream" role="tabpanel" aria-labelledby="settings-tab-stream" data-panel="stream" hidden>
                        <div class="settings-group">
                            <label for="video-quality" class="form-label">Resolução</label>
                            <select id="video-quality" class="form-select">
                                <option value="auto">Automático</option>
                                <option value="1080p">1080p</option>
                                <option value="720p">720p</option>
                                <option value="480p">480p</option>
                                <option value="360p">360p</option>
                            </select>
                        </div>
                        <div class="settings-group">
                            <div class="range-head">
                                <label for="max-bitrate" class="form-label">Taxa de bits máxima</label>
                                <span class="range-value" id="max-bitrate-value">2500 kbps</span>
                            </div>
                            <input type="range" id="max-bitrate" class="form-range" min="500" max="5000" step="500" value="2500">
                            <p class="field-hint">Mais qualidade exige mais internet.</p>
                        </div>
                        <div class="settings-group">
                            <label for="frame-rate" class="form-label">Taxa de quadros</label>
                            <select id="frame-rate" class="form-select">
                                <option value="30">30 FPS</option>
                                <option value="60">60 FPS</option>
                            </select>
                        </div>
                    </section>
                </div>
                <div class="modal-footer">
                    <button type="button" class="btn btn-secondary" id="settings-cancel">Cancelar</button>
                    <button type="button" class="btn btn-primary" id="settings-save">Salvar</button>
                </div>
            </div>
        </div>

        <!-- Confirmação para encerrar a transmissão -->
        <div class="modal-overlay" id="stop-stream-modal" role="dialog" aria-modal="true" aria-labelledby="stop-stream-title">
            <div class="modal panel confirm-modal">
                <div class="modal-header">
                    <h2 id="stop-stream-title">Parar transmissão</h2>
                    <button class="modal-close" id="stop-stream-close" aria-label="Fechar">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                    </button>
                </div>
                <div class="modal-body">
                    <p>A tela ou janela que você está transmitindo deixará de ser vista pelos membros da sala.</p>
                </div>
                <div class="modal-footer">
                    <button type="button" class="btn btn-secondary" id="stop-stream-cancel">Cancelar</button>
                    <button type="button" class="btn btn-danger" id="stop-stream-confirm">Parar transmissão</button>
                </div>
            </div>
        </div>

        <!-- Toast Container -->
        <div class="toast-container" id="toast-container"></div>
    </div>

    <script nonce="<?= $cspNonce ?>">
        window.APP_CONFIG = {
            baseUrl: '<?= $baseUrl ?>',
            wsUrl: '<?= $wsUrl ?>',
            csrfToken: '<?= $csrfToken ?>',
            preferences: <?= $prefsJson ?>,
            debug: <?= Config::get('app.debug') ? 'true' : 'false' ?>,
            room: {
                id: <?= $room->id ?>,
                name: '<?= htmlspecialchars($room->name, ENT_QUOTES) ?>',
                inviteCode: '<?= $room->inviteCode ?>',
                maxParticipants: <?= $room->maxParticipants ?>,
            },
            user: {
                displayName: '<?= htmlspecialchars($displayName, ENT_QUOTES) ?>',
                avatar: <?= json_encode($avatar ?? '') ?>,
                sessionId: '<?= SessionManager::getId() ?>',
            },
            webrtc: <?= json_encode([
                'iceServers' => array_merge(
                    Config::get('webrtc.stun_servers', []),
                    Config::get('webrtc.turn_servers', [])
                ),
                'iceTransportPolicy' => Config::get('webrtc.ice_transport_policy', 'all'),
                'bundlePolicy' => Config::get('webrtc.bundle_policy', 'max-bundle'),
                'rtcpMuxPolicy' => Config::get('webrtc.rtcp_mux_policy', 'require'),
                'iceCandidatePoolSize' => Config::get('webrtc.ice_candidate_pool_size', 10),
            ]) ?>,
        };
    </script>
    <script type="module" src="<?= Url::asset('assets/js/room.js') ?>"></script>
</body>
</html>