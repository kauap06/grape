<?php
/**
 * Grape - salas descobertas na rede local.
 * GET /api/discovery/rooms.php
 */

declare(strict_types=1);

require_once __DIR__ . '/../../../vendor/autoload.php';

use GamingCalls\Config\Config;
use GamingCalls\Models\Room;
use GamingCalls\Support\DiscoveryProtocol;

Config::load(__DIR__ . '/../../../config/config.php');

header('Content-Type: application/json; charset=utf-8');
header('Cache-Control: no-store, max-age=0');
header('X-Content-Type-Options: nosniff');

if (($_SERVER['REQUEST_METHOD'] ?? 'GET') !== 'GET') {
    http_response_code(405);
    echo json_encode(['success' => false, 'error' => 'Requisição inválida']);
    exit;
}

$state = DiscoveryProtocol::readState();
$network = $state['network'];
$ownHost = (string) ($network['host'] ?? '');

/*
 * A API roda no host que criou as salas. O daemon não anuncia as salas locais
 * de volta para o próprio host, por isso a lista precisa combinar:
 *   1. as salas anunciadas por outros computadores (state do daemon);
 *   2. as salas ativas deste próprio host (banco local).
 *
 * Filtrar pelo IP local escondia justamente as salas criadas neste computador
 * de qualquer navegador que abrisse a aplicação pelo host — o cliente web usa
 * esta mesma API. O IP do host não é um critério de "sala de outro computador"
 * quando quem responde é o próprio host.
 */
$rooms = [];
foreach ($state['rooms'] as $room) {
    if (!is_array($room)) {
        continue;
    }
    $code = strtoupper(trim((string) ($room['code'] ?? '')));
    if ($code === '') {
        continue;
    }
    $rooms[$code] = $room;
}

try {
    // '' = todas as salas ativas deste banco, independentemente do IP gravado.
    foreach (Room::findDiscoverableByHost('') as $row) {
        $code = strtoupper(trim((string) ($row['invite_code'] ?? '')));
        $host = trim((string) ($row['host_address'] ?? ''));
        $port = (int) ($row['host_port'] ?? 0);
        if ($code === '' || $host === '' || $port < 1) {
            continue;
        }

        $rooms[$code] = [
            'id' => (int) ($row['id'] ?? 0),
            'code' => $code,
            'name' => (string) ($row['name'] ?? ''),
            'host' => $host,
            'port' => $port,
            'scheme' => 'https',
            'signalingPath' => '/ws',
            'participants' => (int) ($row['active_participants'] ?? 0),
            'maxParticipants' => (int) ($row['max_participants'] ?? 0),
            'lastSeenAt' => time() * 1000,
            'expiresAt' => (time() + intdiv(DiscoveryProtocol::ttlMs(), 1000)) * 1000,
            'source' => 'local',
        ];
    }
} catch (\Throwable $e) {
    // Se o banco local estiver indisponível, as salas da rede continuam úteis.
    error_log('Discovery local rooms failed: ' . $e->getMessage());
}

echo json_encode([
    'success' => true,
    'protocol' => DiscoveryProtocol::VERSION,
    'network' => $network,
    'rooms' => array_values($rooms),
    'updatedAt' => $state['updatedAt'],
], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
