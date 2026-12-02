<?php
/**
 * Grape - daemon de descoberta de salas na rede local.
 *
 * Roda em PHP CLI no mesmo Job Object do launcher. Escuta e envia datagramas
 * UDP apenas na interface detectada (Radmin VPN primeiro), sem servidor
 * central, sem internet e sem varrer outras redes.
 */

declare(strict_types=1);

if (PHP_SAPI !== 'cli') {
    http_response_code(404);
    exit;
}

require_once dirname(__DIR__) . DIRECTORY_SEPARATOR . 'vendor' . DIRECTORY_SEPARATOR . 'autoload.php';

use GamingCalls\Config\Config;
use GamingCalls\Database\Database;
use GamingCalls\Models\Room;
use GamingCalls\Support\DiscoveryProtocol;
use GamingCalls\Support\NetworkInterfaceDetector;
use GamingCalls\Support\RoomCode;

Config::load(dirname(__DIR__) . DIRECTORY_SEPARATOR . 'config' . DIRECTORY_SEPARATOR . 'config.php');
Database::setConfig(Config::get('database'));

const DETECT_INTERVAL_MS = 20000;
const DETECT_RETRY_MS = 10000;
const STATE_WRITE_INTERVAL_MS = 1000;

function logLine(string $message): void
{
    $line = '[' . date('Y-m-d H:i:s') . '] ' . $message . PHP_EOL;
    @fwrite(STDERR, $line);
}

function parsePeerIp(string $peer): string
{
    $host = parse_url('udp://' . $peer, PHP_URL_HOST);
    if (is_string($host) && filter_var($host, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) !== false) {
        return $host;
    }
    if (preg_match('/^\[?([0-9.]+)(?:\]:|:)\d+$/', $peer, $matches) === 1
        && filter_var($matches[1], FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) !== false
    ) {
        return $matches[1];
    }
    return '';
}

/**
 * Envia pelo socket que ja escuta. Se o Windows recusar o broadcast, tenta
 * um socket cliente com SO_BROADCAST; os destinos continuam restritos ao
 * broadcast da interface e aos vizinhos conhecidos nela.
 */
function sendDatagram($socket, string $payload, string $target, int $port): bool
{
    if ($target === '') {
        return false;
    }
    $address = $target . ':' . $port;
    $written = @stream_socket_sendto($socket, $payload, 0, $address);
    if ($written === strlen($payload)) {
        return true;
    }

    $context = stream_context_create(['socket' => ['so_broadcast' => true]]);
    $client = @stream_socket_client('udp://' . $address, $errno, $errstr, 1, STREAM_CLIENT_CONNECT, $context);
    if (!is_resource($client)) {
        return false;
    }
    $ok = @fwrite($client, $payload) === strlen($payload);
    fclose($client);
    return $ok;
}

$port = DiscoveryProtocol::port();
$instanceId = bin2hex(random_bytes(16));
$intervalMs = DiscoveryProtocol::intervalMs();
$ttlMs = DiscoveryProtocol::ttlMs();
$context = stream_context_create(['socket' => ['so_broadcast' => true]]);
$socket = @stream_socket_server(
    'udp://0.0.0.0:' . $port,
    $errno,
    $errstr,
    STREAM_SERVER_BIND,
    $context
);

if (!is_resource($socket)) {
    logLine('Falha ao abrir UDP ' . $port . ': ' . $errstr);
    DiscoveryProtocol::writeState(DiscoveryProtocol::emptyState('unavailable', 'Nao foi possivel abrir a porta de descoberta'));
    exit(1);
}
stream_set_blocking($socket, false);
stream_set_timeout($socket, 0, 100000);

$network = null;
$lastDetectAt = 0;
$nextDetectAt = 0;
$nextAdvertiseAt = 0;
$lastStateWriteAt = 0;
$lastDetectIdentity = '';
$knownPeers = [];
$rooms = [];

DiscoveryProtocol::writeState(DiscoveryProtocol::emptyState('starting'));
logLine('Descoberta iniciada na porta UDP ' . $port . '; versao ' . DiscoveryProtocol::VERSION);

while (true) {
    $now = DiscoveryProtocol::nowMs();

    if ($now >= $nextDetectAt) {
        $detected = NetworkInterfaceDetector::detect();
        $lastDetectAt = $now;
        if (is_array($detected)) {
            $identity = $detected['host'] . '|' . $detected['broadcast'] . '|' . $detected['interfaceIndex'];
            if ($identity !== $lastDetectIdentity) {
                $rooms = [];
                $knownPeers = [];
                $lastDetectIdentity = $identity;
                logLine('Interface: ' . $detected['label'] . ' ' . $detected['host'] . '/' . $detected['prefix']
                    . ' -> broadcast ' . $detected['broadcast']);
            }
            $network = $detected;
            foreach ($detected['peers'] as $peer) {
                if (NetworkInterfaceDetector::sameSubnet($peer, $network['host'], $network['prefix'])) {
                    $knownPeers[$peer] = $now;
                }
            }
            $nextDetectAt = $now + DETECT_INTERVAL_MS;
        } else {
            if ($network !== null) {
                logLine('Nenhuma interface local disponivel; descoberta pausada');
            }
            $network = null;
            $rooms = [];
            $knownPeers = [];
            $lastDetectIdentity = '';
            $nextDetectAt = $now + DETECT_RETRY_MS;
        }
    }

    // Recebe todos os anuncios disponiveis sem bloquear o loop.
    while (true) {
        $peer = '';
        $packet = @stream_socket_recvfrom($socket, DiscoveryProtocol::MAX_PACKET_BYTES, 0, $peer);
        if ($packet === false) {
            break;
        }
        if ($packet === '') {
            continue;
        }

        $sender = parsePeerIp($peer);
        if ($sender === '' || $network === null || !NetworkInterfaceDetector::sameSubnet($sender, $network['host'], $network['prefix'])) {
            continue;
        }
        if ($sender === $network['host']) {
            continue; // eco do proprio host
        }

        $announcement = DiscoveryProtocol::decodeAnnouncement($packet, $sender);
        if ($announcement === null || hash_equals($instanceId, $announcement['instanceId'])) {
            continue;
        }

        $knownPeers[$sender] = $now;
        $source = $announcement['instanceId'];
        foreach (array_keys($rooms) as $key) {
            if ($rooms[$key]['source'] === $source) {
                unset($rooms[$key]);
            }
        }

        $expiresAt = $now + $ttlMs;
        foreach ($announcement['rooms'] as $room) {
            $key = $source . '|' . $room['code'];
            $rooms[$key] = [
                'id' => (int) $room['id'],
                'code' => (string) $room['code'],
                'name' => (string) $room['name'],
                'host' => $announcement['host'],
                'port' => $announcement['port'],
                'signalingPath' => '/ws',
                'participants' => (int) $room['participants'],
                'maxParticipants' => (int) $room['maxParticipants'],
                'lastSeenAt' => $now,
                'expiresAt' => $expiresAt,
                'source' => $source,
            ];
        }
    }

    foreach (array_keys($rooms) as $key) {
        if ($rooms[$key]['expiresAt'] < $now) {
            unset($rooms[$key]);
        }
    }
    foreach (array_keys($knownPeers) as $peer) {
        if ($now - $knownPeers[$peer] > max(15000, $ttlMs * 2)) {
            unset($knownPeers[$peer]);
        }
    }

    if ($network !== null && $now >= $nextAdvertiseAt) {
        $payloadRooms = [];
        try {
            $rows = Room::findDiscoverableByHost($network['host']);
            foreach ($rows as $row) {
                $code = strtoupper((string) ($row['invite_code'] ?? ''));
                $decoded = RoomCode::decode($code);
                if (!$decoded || $decoded['host'] !== $network['host']) {
                    continue;
                }
                $max = (int) ($row['max_participants'] ?? 0);
                $participants = (int) ($row['active_participants'] ?? 0);
                if ($max < 2 || $max > 10 || $participants < 0 || $participants > $max) {
                    continue;
                }
                $payloadRooms[] = [
                    'id' => (int) ($row['id'] ?? 0),
                    'code' => $code,
                    'name' => (string) ($row['name'] ?? ''),
                    'participants' => $participants,
                    'maxParticipants' => $max,
                ];
            }
        } catch (\Throwable $e) {
            logLine('Falha ao ler salas: ' . $e->getMessage());
        }

        $announcement = [
            'magic' => DiscoveryProtocol::MAGIC,
            'protocol' => DiscoveryProtocol::VERSION,
            'instanceId' => $instanceId,
            'sentAt' => $now,
            'host' => $network['host'],
            'port' => RoomCode::PORT,
            'signalingPath' => '/ws',
            'rooms' => $payloadRooms,
        ];
        $payload = DiscoveryProtocol::encodeAnnouncement($announcement);
        // Nomes longos em UTF-8 podem estourar o datagrama. Retira as ultimas
        // salas ate caber; as demais continuam sendo descobertas.
        while ($payload === '' && $payloadRooms !== []) {
            array_pop($payloadRooms);
            $announcement['rooms'] = $payloadRooms;
            $payload = DiscoveryProtocol::encodeAnnouncement($announcement);
        }

        if ($payload !== '') {
            $targets = [
                $network['broadcast'] => true,
                // Alguns adaptadores (principalmente VPN) entregam o broadcast
                // limitado mesmo quando o direcionado é descartado.
                '255.255.255.255' => true,
            ];
            foreach ($knownPeers as $peer => $seenAt) {
                if ($peer !== $network['host']
                    && NetworkInterfaceDetector::sameSubnet($peer, $network['host'], $network['prefix'])
                ) {
                    $targets[$peer] = true;
                }
            }
            foreach (array_keys($targets) as $target) {
                if (!sendDatagram($socket, $payload, (string) $target, $port)) {
                    logLine('Falha ao enviar anuncio para ' . $target);
                }
            }
        }
        $nextAdvertiseAt = $now + $intervalMs;
    }

    if ($now - $lastStateWriteAt >= STATE_WRITE_INTERVAL_MS) {
        $roomList = array_values($rooms);
        usort($roomList, static function (array $a, array $b): int {
            return strcasecmp($a['name'], $b['name']) ?: strcmp($a['code'], $b['code']);
        });
        $stateRooms = [];
        foreach ($roomList as $room) {
            unset($room['source']);
            $stateRooms[] = $room;
        }

        DiscoveryProtocol::writeState([
            'protocol' => DiscoveryProtocol::VERSION,
            'network' => [
                'state' => $network !== null ? 'available' : 'unavailable',
                'available' => $network !== null,
                'label' => $network['label'] ?? '',
                'host' => $network['host'] ?? '',
                'broadcast' => $network['broadcast'] ?? '',
                'error' => $network !== null ? null : 'Nenhuma rede local disponivel',
                'checkedAt' => $lastDetectAt,
            ],
            'rooms' => $stateRooms,
        ]);
        $lastStateWriteAt = $now;
    }

    usleep(100000);
}
