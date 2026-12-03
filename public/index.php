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

// Versao exibida na barra lateral, na pagina Sobre e na assinatura da build.
$version = (string) Config::get('app.version', '1.5.1');

$repoUrl = 'https://github.com/kauap06/grape';
$githubIssuesUrl = $repoUrl . '/issues';
$latestReleaseUrl = $repoUrl . '/releases/latest';
?>
<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<meta name="description" content="Grape - conversas com voz, video e transmissao de tela">
<meta name="theme-color" content="#0a090e">
<link rel="icon" type="image/png" sizes="32x32" href="<?= Url::asset('assets/img/logo-grape-32.png') ?>">
<link rel="preload" href="<?= $baseUrl ?>/assets/fonts/plus-jakarta-sans-latin.woff2" as="font" type="font/woff2" crossorigin>
<title>Grape</title>
<link rel="stylesheet" href="<?= Url::asset('assets/css/main.css') ?>">
<link rel="stylesheet" href="<?= Url::asset('assets/css/theme.css') ?>">
<link rel="stylesheet" href="<?= Url::asset('assets/css/home.css') ?>">
</head>
<body class="theme-grape page-home" data-view="home">
<div class="app-container">
<aside class="sidebar" aria-label="Navegação do Grape">
<div class="sidebar-brand">
<img class="sidebar-mark" src="<?= Url::asset('assets/img/logo-grape.png') ?>" width="36" height="35" alt="" decoding="async" fetchpriority="high">
<span class="sidebar-wordmark">grape</span>
</div>

<nav class="sidebar-nav" aria-label="Seções do Grape">
<button type="button" class="side-link is-active" data-nav="home" aria-current="page">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 10.5 12 3.5l8.5 7"/><path d="M5.5 9.6V20h13V9.6"/><path d="M9.7 20v-5.3h4.6V20"/></svg>
<span>Início</span>
</button>
<button type="button" class="side-link" data-nav="settings">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2.1"/><circle cx="9" cy="12" r="2.1"/><circle cx="17" cy="18" r="2.1"/></svg>
<span>Configurações</span>
</button>
<button type="button" class="side-link" data-nav="sounds">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 17V6l11-1.8v11"/><circle cx="6.2" cy="17.4" r="2.8"/><circle cx="17.2" cy="15.6" r="2.8"/></svg>
<span>Sons</span>
</button>
<button type="button" class="side-link" data-nav="about">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.6"/><path d="M12 11v5"/><path d="M12 8h.01"/></svg>
<span>Sobre</span>
</button>
</nav>

<div class="sidebar-foot">
<span class="sidebar-version">v<?= htmlspecialchars($version) ?></span>
</div>
</aside>

<main class="workspace" id="main">

<!-- ===================== INICIO ===================== -->
<section class="view view-home" data-view-panel="home" aria-labelledby="home-title">
<h1 class="sr-only" id="home-title">Início</h1>
<div class="workspace-grid">

<div class="ws-col ws-col--left">

<section class="panel profile-panel" aria-labelledby="profile-title">
<h2 class="panel-title" id="profile-title">Perfil</h2>
<div class="identity">
<button type="button" class="avatar-preview" id="avatar-preview" aria-label="Trocar foto do perfil" title="Trocar foto">
<span id="avatar-initials"><?= $displayName ? htmlspecialchars(strtoupper($displayName[0])) : '?' ?></span>
</button>
<div class="identity-fields">
<div class="field">
<label for="display-name" class="field-label">Nome</label>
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
<button type="button" class="btn btn-primary" id="save-profile-btn">Salvar</button>
</div>
</div>
</div>
</div>
<div class="identity-actions">
<input type="file" id="avatar-upload" accept="image/*" hidden>
<button type="button" class="btn btn-secondary btn-sm" id="custom-avatar-btn">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 18.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5v-9A1.5 1.5 0 0 1 4.5 8H7l1.8-2.5h6.4L17 8h2.5A1.5 1.5 0 0 1 21 9.5z"/><circle cx="12" cy="13" r="3.2"/></svg>
<span id="avatar-btn-label"><?= $avatar ? 'Trocar foto' : 'Escolher foto' ?></span>
</button>
<button type="button" class="link-btn" id="remove-avatar-btn"<?= $avatar ? '' : ' hidden' ?>>Remover foto</button>
</div>
</section>

<section class="panel rooms-panel" aria-labelledby="rooms-title">
<h2 class="panel-title" id="rooms-title">Salas</h2>

<div class="room-action">
<h3>Criar uma sala</h3>
<div class="create-fields">
<div class="form-group">
<label for="room-name" class="field-label">Nome da sala</label>
<input type="text" id="room-name" class="form-input" placeholder="Sala do time" maxlength="100" autocomplete="off">
</div>
<div class="form-group form-group--count">
<label for="max-participants" class="field-label">Pessoas</label>
<input type="number" id="max-participants" class="form-input" value="8" min="2" max="10" title="Entre 2 e 10 pessoas">
</div>
</div>
<button type="button" class="btn btn-primary create-btn" id="create-room-btn">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 5.5v13l11-6.5z"/></svg>
<span class="btn-label">Criar sala</span>
</button>
</div>

<div class="action-divider" role="presentation"><span>ou</span></div>

<div class="room-action">
<h3>Entrar com um código</h3>
<div class="join-row">
<label for="invite-code" class="sr-only">Código ou link do convite</label>
<input type="text" id="invite-code" class="form-input form-input-code" placeholder="Código ou link" maxlength="512" autocomplete="off" spellcheck="false">
<button type="button" class="btn btn-secondary join-pill" id="join-room-btn">
<span class="btn-label">Entrar</span>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h13"/><path d="m13 6 6 6-6 6"/></svg>
</button>
</div>
</div>
</section>
</div>

<div class="ws-col ws-col--right">

<section class="panel discover-panel" aria-labelledby="discovery-title">
<div class="panel-head">
<div class="panel-heading">
<h2 class="panel-title" id="discovery-title">Salas disponíveis</h2>
<span class="panel-count" id="discovery-count" hidden></span>
</div>
<button type="button" class="icon-btn refresh-btn" id="refresh-rooms-btn" aria-label="Atualizar salas" title="Atualizar salas">
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-.6 4"/><path d="M20 4.5V11h-6.5"/></svg>
</button>
</div>

<div class="discovery-meta" id="discovery-meta">
<span class="discovery-dot" aria-hidden="true"></span>
<span id="discovery-meta-text" aria-live="polite">Procurando na rede…</span>
</div>

<div class="active-rooms" id="active-rooms">
<div class="rooms-empty" id="rooms-empty">
<strong id="rooms-empty-title">Nenhuma sala por aqui</strong>
<p id="rooms-empty-detail">Crie uma sala neste computador ou peça o código a alguém na mesma rede.</p>
</div>
<div class="rooms-list" id="rooms-list" role="list" aria-label="Salas ativas na rede"></div>
</div>
</section>

<section class="panel quick-panel" aria-labelledby="quick-title">
<div class="panel-head">
<h2 class="panel-title" id="quick-title">Ajustes rápidos</h2>
<button type="button" class="link-btn link-btn--arrow" id="settings-btn-quick" aria-label="Abrir configurações">Configurações</button>
</div>
<div class="quick-grid">
<button type="button" class="quick-tile" id="quick-video" data-setting="video">
<span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2.8" y="6" width="12.8" height="12" rx="1.5"/><path d="m15.6 11 5-3.2v8.4l-5-3.2"/></svg></span>
<span class="quick-copy">
<span class="quick-label">Vídeo</span>
<small class="quick-value" id="quick-video-value">Automático</small>
</span>
</button>
<button type="button" class="quick-tile" id="quick-audio" data-setting="audio">
<span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="2.8" width="6" height="10.4" rx="3"/><path d="M5.8 11a6.2 6.2 0 0 0 12.4 0"/><path d="M12 17.2V21"/></svg></span>
<span class="quick-copy">
<span class="quick-label">Microfone</span>
<small class="quick-value" id="quick-audio-value">Padrão do sistema</small>
</span>
</button>
<button type="button" class="quick-tile" id="quick-camera" data-setting="camera">
<span class="quick-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 18.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5v-9A1.5 1.5 0 0 1 4.5 8H7l1.8-2.5h6.4L17 8h2.5A1.5 1.5 0 0 1 21 9.5z"/><circle cx="12" cy="13" r="3.2"/></svg></span>
<span class="quick-copy">
<span class="quick-label">Câmera</span>
<small class="quick-value" id="quick-camera-value">Padrão do sistema</small>
</span>
</button>
</div>
</section>

<section class="panel feedback-panel" aria-labelledby="feedback-title">
<div class="feedback-copy">
<h2 class="feedback-title" id="feedback-title">Encontrou um problema?</h2>
<p>Conte o que aconteceu para a gente corrigir.</p>
</div>
<a class="btn btn-secondary btn-sm github-btn" href="<?= htmlspecialchars($githubIssuesUrl) ?>" target="_blank" rel="noopener noreferrer" aria-label="Reportar no GitHub (abre em uma nova aba)">
<svg class="github-mark" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" fill-rule="evenodd" d="M8 0C3.58 0 0 3.64 0 8.13c0 3.59 2.29 6.63 5.47 7.71.4.07.55-.17.55-.39 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.59 1.23.83.72 1.22 1.87.88 2.33.67.07-.53.28-.88.51-1.08-1.78-.2-3.64-.9-3.64-4.01 0-.89.31-1.61.83-2.18-.08-.2-.36-1.02.08-2.12 0 0 .67-.22 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.52.57.83 1.29.83 2.18 0 3.12-1.87 3.81-3.65 4.01.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8.13C16 3.64 12.42 0 8 0z"/></svg>
Reportar no GitHub
</a>
</section>
</div>
</div>
</section>

<!-- ===================== CONFIGURACOES ===================== -->
<section class="view view-page" data-view-panel="settings" aria-labelledby="settings-title" hidden>
<div class="page">
<header class="page-head">
<h1 id="settings-title">Configurações</h1>
<p>Aparelhos, qualidade e segurança das chamadas.</p>
</header>

<div class="settings-grid">
<section class="panel settings-block settings-block--wide" aria-labelledby="devices-title">
<h2 class="panel-title" id="devices-title">Dispositivos</h2>
<p class="block-note">O que o Grape usa nas chamadas.</p>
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
<button type="button" class="btn btn-secondary btn-sm" id="test-media-btn">Testar dispositivos</button>
</section>

<section class="panel settings-block" aria-labelledby="calls-title">
<h2 class="panel-title" id="calls-title">Chamadas</h2>
<label class="setting-row" for="auto-mute">
<input type="checkbox" id="auto-mute" class="switch-input">
<span class="setting-copy">
<span class="setting-title">Entrar com microfone desligado</span>
<small>Vale para as próximas salas</small>
</span>
<span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
</label>
<div class="call-fields">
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
<div class="range-head">
<label for="max-bitrate" class="form-label">Taxa de bits</label>
<span id="max-bitrate-value" class="range-value">2500 kbps</span>
</div>
<input type="range" id="max-bitrate" class="form-range" min="500" max="5000" step="500" value="2500">
</div>
</div>
</section>

<section class="panel settings-block" aria-labelledby="interface-title">
<h2 class="panel-title" id="interface-title">Aparência</h2>
<label class="setting-row" for="compact-mode">
<input type="checkbox" id="compact-mode" class="switch-input" role="switch">
<span class="setting-copy">
<span class="setting-title">Modo compacto</span>
<small>Superfícies planas, sem animações</small>
</span>
<span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
</label>
</section>

<section class="panel settings-block" aria-labelledby="cert-title">
<h2 class="panel-title" id="cert-title">Certificado</h2>
<div class="ca-status" id="ca-status" data-state="checking">
<span class="ca-dot" aria-hidden="true"></span>
<div class="ca-status-text">
<strong id="ca-title">Verificando…</strong>
<small id="ca-detail"></small>
</div>
<button type="button" class="btn btn-secondary btn-sm ca-check" id="ca-check-btn">Verificar</button>
</div>
<p class="settings-hint" id="ca-hint" hidden></p>
<details class="ca-details" id="ca-paths" hidden>
<summary>Caminhos do certificado</summary>
<div>
<span>Certificado</span>
<code id="ca-cert-path"></code>
</div>
<div id="ca-installer-row" hidden>
<span>Instalador</span>
<code id="ca-installer-path"></code>
</div>
</details>
</section>

<section class="panel settings-block" aria-labelledby="data-title">
<h2 class="panel-title" id="data-title">Dados</h2>
<p class="block-note">Apaga perfil, preferências, dispositivos e sons salvos neste navegador. Não dá para desfazer.</p>
<button type="button" class="btn btn-danger" id="reset-data-btn">Apagar dados</button>
</section>
</div>
</div>
</section>

<!-- ===================== SONS ===================== -->
<section class="view view-page" data-view-panel="sounds" aria-labelledby="sounds-title" hidden>
<div class="page page--narrow">
<header class="page-head">
<h1 id="sounds-title">Sons</h1>
<p>Avisos de entrada, saída e microfone.</p>
</header>

<section class="panel sounds-panel" aria-label="Avisos da sala">
<p class="block-note">Os arquivos ficam neste navegador. Cada um pode ter até 5 MB.</p>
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
</section>
</div>
</section>

<!-- ===================== SOBRE ===================== -->
<section class="view view-page" data-view-panel="about" aria-labelledby="about-title" hidden>
<div class="page">
<header class="page-head">
<h1 id="about-title">Sobre</h1>
<p>Conversas por voz, vídeo e tela direto do seu computador.</p>
</header>

<div class="about-grid">
<section class="panel about-intro" aria-labelledby="about-what">
<img class="about-mark" src="<?= Url::asset('assets/img/logo-grape.png') ?>" width="40" height="39" alt="" decoding="async">
<div>
<h2 class="panel-title" id="about-what">O que é o Grape</h2>
<p>Uma forma simples de ficar junto: crie uma sala no seu computador e convide as pessoas por um código. Elas entram pelo navegador, sem conta e sem instalar nada.</p>
</div>
</section>

<section class="panel about-features" aria-labelledby="about-features-title">
<h2 class="panel-title" id="about-features-title">O que dá para fazer</h2>
<ul class="feature-list">
<li>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="2.8" width="6" height="10.4" rx="3"/><path d="M5.8 11a6.2 6.2 0 0 0 12.4 0"/><path d="M12 17.2V21"/></svg>
<span>Conversar por voz e vídeo, com até 10 pessoas na sala.</span>
</li>
<li>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.8" y="4" width="18.4" height="12.4" rx="1.5"/><path d="M9 20.4h6M12 16.4v4"/></svg>
<span>Compartilhar a tela inteira, uma janela ou uma aba.</span>
</li>
<li>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20.5 12a8.5 8.5 0 0 1-12.2 7.7L3.5 20.5l1-4.6A8.5 8.5 0 1 1 20.5 12z"/></svg>
<span>Trocar mensagens no chat durante a chamada.</span>
</li>
<li>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3 5 6v5.5c0 4.2 2.9 7.4 7 9.5 4.1-2.1 7-5.3 7-9.5V6z"/><path d="m9.2 12 2 2 3.7-3.8"/></svg>
<span>Salas privadas na mesma rede, com o host no comando.</span>
</li>
</ul>
</section>

<section class="panel about-links" aria-labelledby="about-links-title">
<h2 class="panel-title" id="about-links-title">Repositório</h2>
<a class="link-row" href="<?= htmlspecialchars($repoUrl) ?>" target="_blank" rel="noopener noreferrer">
<span>Código no GitHub</span>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6"/><path d="M20 4 11 13"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
</a>
<a class="link-row" href="<?= htmlspecialchars($githubIssuesUrl) ?>" target="_blank" rel="noopener noreferrer">
<span>Reportar um problema</span>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6"/><path d="M20 4 11 13"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
</a>
<a class="link-row" href="<?= htmlspecialchars($latestReleaseUrl) ?>" target="_blank" rel="noopener noreferrer">
<span>Última versão publicada</span>
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6"/><path d="M20 4 11 13"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
</a>
<div class="version-row">
<span>Versão instalada</span>
<span class="version-value">v<?= htmlspecialchars($version) ?></span>
</div>
<p class="about-license">Distribuído sob a licença MIT.</p>
</section>
</div>
</div>
</section>

</main>
</div>

<div class="toast-container" id="toast-container"></div>
<div class="build-signature" aria-label="Build <?= htmlspecialchars($version) ?>">build <?= htmlspecialchars($version) ?></div>

<script nonce="<?= $cspNonce ?>">
window.APP_CONFIG = {
baseUrl: '<?= $baseUrl ?>',
wsUrl: '<?= $wsUrl ?>',
csrfToken: '<?= $csrfToken ?>',
preferences: <?= $prefsJson ?>,
debug: <?= Config::get('app.debug') ? 'true' : 'false' ?>,
};
</script>
<script type="module" src="<?= Url::asset('assets/js/home.js') ?>"></script>
</body>
</html>
