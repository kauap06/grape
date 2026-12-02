<?php
/**
 * Grape - confere se uma sala descoberta ainda esta acessivel.
 * POST /api/discovery/check.php { code }
 *
 * A consulta e feita pelo PHP local, que ja esta no mesmo contexto de rede do
 * daemon. O navegador nao precisa de CORS nem de abrir a rede para a pagina.
 */

declare(strict_types=1);

require_once __DIR__ . '/../../../vendor/autoload.php';

use GamingCalls\Config\Config;
use GamingCalls\Models\Room;
use GamingCalls\Session\SessionManager;
use GamingCalls\Support\DiscoveryProtocol;
use GamingCalls\Support\RoomCode;

Config::load(__DIR__ . '/../../../config/config.php');
SessionManager::start();

header('Content-Type: application/json; charset=utf-8');
header('Cache-Control: no-store, max-age=0');
header('X-Content-Type-Options: nosniff');

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') {
    http_response_code(405);
    echo json_encode(['success' => false, 'error' => 'Requisição inválida']);
    exit;
}

$csrfToken = $_SERVER['HTTP_X_CSRF_TOKEN'] ?? $_POST['csrf_token'] ?? '';
if (!SessionManager::validateCsrfToken($csrfToken)) {
    http_response_code(403);
    echo json_encode(['success' => false, 'error' => 'Sessão expirada. Recarregue a página']);
    exit;
}

$input = json_decode(file_get_contents('php://input'), true);
if (!is_array($input)) {
    $input = $_POST;
}
$code = strtoupper(trim((string) ($input['code'] ?? '')));
$decoded = RoomCode::decode($code);

if (!$decoded || !RoomCode::isShareableIpv4($decoded['host'])) {
    http_response_code(400);
    echo json_encode(['success' => false, 'error' => 'Código de sala inválido']);
    exit;
}

$state = DiscoveryProtocol::readState();
$network = $state['network'];
$ownHost = (string) ($network['host'] ?? '');
$isLocalRoom = $ownHost !== '' && $decoded['host'] === $ownHost;
$localRoom = Room::findByInviteCode($code);

if ($isLocalRoom || $localRoom !== null) {
    /*
     * Sala local: o daemon não devolve as próprias salas no state,
     * então a confirmação vem do banco. Não chamamos HTTPS para nós mesmos:
     * em algumas máquinas o IP do Radmin não aceita conexão local e o check
     * falhava mesmo com a sala ativa.
     */
       if ($localRoom === null) {
        echo json_encode(['success' => true, 'available' => true, 'roomFound' => false, 'message' => 'A sala foi encerrada']);
        exit;
    }

    $localData = $localRoom->toArray();
    echo json_encode([
        'success' => true,
        'available' => true,
        'roomFound' => true,
        'canJoin' => $localRoom->canJoin(),
        'participants' => (int) ($localData['participant_count'] ?? 0),
        'maxParticipants' => (int) ($localData['max_participants'] ?? 0),
    ], JSON_UNESCAPED_UNICODE);
    exit;
}

if (($network['state'] ?? '') !== 'available') {
    http_response_code(409);
    echo json_encode(['success' => false, 'error' => 'Descoberta indisponível nesta rede']);
    exit;
}

$known = null;
foreach ($state['rooms'] as $room) {
    if (($room['code'] ?? '') === $code && ($room['host'] ?? '') === $decoded['host']) {
        $known = $room;
        break;
    }
}
if ($known === null) {
    http_response_code(404);
    echo json_encode(['success' => false, 'error' => 'Sala não encontrada na rede']);
    exit;
}

$host = (string) $decoded['host'];
$port = (int) $decoded['port'];
$url = 'https://' . $host . ':' . $port . '/api/rooms/status.php?code=' . rawurlencode($code);

/**
 * A checagem e somente de disponibilidade: nenhuma credencial e enviada. O
 * WebView valida o certificado normalmente ao abrir a sala; aqui desativamos a
 * verificacao para nao depender do repositório de CAs do PHP portatil.
 */
$body = '';
$ch = curl_init($url);
if ($ch === false) {
    echo json_encode(['success' => true, 'available' => false, 'roomFound' => null, 'message' => 'Host indisponível']);
    exit;
}
curl_setopt_array($ch, [
    CURLOPT_RETURNTRANSFER => false,
    CURLOPT_FOLLOWLOCATION => false,
    CURLOPT_CONNECTTIMEOUT_MS => 1500,
    CURLOPT_TIMEOUT_MS => 2500,
    CURLOPT_SSL_VERIFYPEER => false,
    CURLOPT_SSL_VERIFYHOST => 0,
    CURLOPT_USERAGENT => 'Grape discovery check',
    CURLOPT_HTTPHEADER => ['Accept: application/json'],
    CURLOPT_WRITEFUNCTION => static function ($curl, string $chunk) use (&$body): int {
        if (strlen($body) + strlen($chunk) > 65536) {
            return 0;
        }
        $body .= $chunk;
        return strlen($chunk);
    },
]);
$ok = curl_exec($ch);
$status = (int) curl_getinfo($ch, CURLINFO_RESPONSE_CODE);
$error = curl_error($ch);
curl_close($ch);

if ($ok === false || $status === 0) {
    echo json_encode([
        'success' => true,
        'available' => false,
        'roomFound' => null,
        'message' => $error !== '' ? 'Host indisponível' : 'Não foi possível falar com o host',
    ]);
    exit;
}

if ($status === 404) {
    echo json_encode(['success' => true, 'available' => true, 'roomFound' => false, 'message' => 'A sala foi encerrada']);
    exit;
}

$data = json_decode($body, true);
if ($status !== 200 || !is_array($data) || ($data['success'] ?? false) !== true
    || (($data['room']['invite_code'] ?? '') !== $code)
) {
    echo json_encode([
        'success' => true,
        'available' => $status >= 200 && $status < 500,
        'roomFound' => null,
        'message' => 'Resposta inesperada do host',
    ]);
    exit;
}

echo json_encode([
    'success' => true,
    'available' => true,
    'roomFound' => true,
    'canJoin' => (bool) ($data['can_join'] ?? false),
    'participants' => (int) ($data['room']['participant_count'] ?? 0),
    'maxParticipants' => (int) ($data['room']['max_participants'] ?? 0),
], JSON_UNESCAPED_UNICODE);
