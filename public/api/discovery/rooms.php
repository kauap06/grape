<?php
/**
 * Grape - salas descobertas na rede local.
 * GET /api/discovery/rooms.php
 */

declare(strict_types=1);

require_once __DIR__ . '/../../../vendor/autoload.php';

use GamingCalls\Config\Config;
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

// Nunca oferecer a sala do proprio computador como se fosse de outro host.
$state['rooms'] = array_values(array_filter(
    $state['rooms'],
    static fn(array $room): bool => ($room['host'] ?? '') !== $ownHost
));

echo json_encode([
    'success' => true,
    'protocol' => DiscoveryProtocol::VERSION,
    'network' => $network,
    'rooms' => $state['rooms'],
    'updatedAt' => $state['updatedAt'],
], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
