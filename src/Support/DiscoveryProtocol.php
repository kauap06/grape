<?php
/**
 * Grape - protocolo de descoberta de salas na rede local.
 *
 * O host publica um datagrama UDP com as salas ativas. O daemon grava o que
 * recebeu em data/discovery-state.json; a home consulta esse estado pela API
 * local. Nada sai para a internet e nenhum servidor central participa.
 */

declare(strict_types=1);

namespace GamingCalls\Support;

final class DiscoveryProtocol
{
    public const MAGIC = 'grape.discovery';
    public const VERSION = 1;
    public const DEFAULT_PORT = 45873;
    public const DEFAULT_INTERVAL_MS = 3000;
    public const DEFAULT_TTL_MS = 9000;
    public const MAX_ROOMS = 32;
    public const MAX_PACKET_BYTES = 8192;

    public static function port(): int
    {
        $value = (int) (getenv('GRAPE_DISCOVERY_PORT') ?: self::DEFAULT_PORT);
        return $value >= 1024 && $value <= 65535 ? $value : self::DEFAULT_PORT;
    }

    public static function intervalMs(): int
    {
        $value = (int) (getenv('GRAPE_DISCOVERY_INTERVAL_MS') ?: self::DEFAULT_INTERVAL_MS);
        return max(1000, min(15000, $value));
    }

    public static function ttlMs(): int
    {
        $value = (int) (getenv('GRAPE_DISCOVERY_TTL_MS') ?: self::DEFAULT_TTL_MS);
        return max(4000, min(30000, $value));
    }

    public static function nowMs(): int
    {
        return (int) floor(microtime(true) * 1000);
    }

    public static function stateFile(): string
    {
        $override = getenv('GRAPE_DISCOVERY_STATE');
        if (is_string($override) && trim($override) !== '') {
            return $override;
        }

        return dirname(__DIR__, 2) . DIRECTORY_SEPARATOR . 'data' . DIRECTORY_SEPARATOR . 'discovery-state.json';
    }

    /**
     * Estado inicial ou de indisponibilidade mostrado pela home.
     */
    public static function emptyState(string $state = 'starting', ?string $error = null): array
    {
        return [
            'protocol' => self::VERSION,
            'network' => [
                'state' => $state,
                'available' => $state === 'available' ? true : ($state === 'unavailable' ? false : null),
                'label' => '',
                'host' => '',
                'broadcast' => '',
                'error' => $error,
                'checkedAt' => self::nowMs(),
            ],
            'rooms' => [],
            'updatedAt' => self::nowMs(),
        ];
    }

    public static function readState(): array
    {
        $path = self::stateFile();
        $raw = '';
        $handle = @fopen($path, 'rb');
        if ($handle !== false) {
            @flock($handle, LOCK_SH);
            $raw = (string) stream_get_contents($handle);
            @flock($handle, LOCK_UN);
            fclose($handle);
        }

        // Arquivos editados manualmente no Windows podem ganhar BOM.
        if (str_starts_with($raw, "\xEF\xBB\xBF")) {
            $raw = substr($raw, 3);
        }

        $data = json_decode($raw, true);
        if (!is_array($data) || !isset($data['network']) || !is_array($data['network'])) {
            return self::emptyState('unavailable', 'A descoberta local não está ativa');
        }

        $updatedAt = (int) ($data['updatedAt'] ?? 0);
        $maxAge = max(15000, self::ttlMs() * 2);
        if ($updatedAt <= 0 || (self::nowMs() - $updatedAt) > $maxAge) {
            return self::emptyState('unavailable', 'A descoberta parou de responder');
        }

        $state = (string) ($data['network']['state'] ?? 'starting');
        if (!in_array($state, ['starting', 'available', 'unavailable'], true)) {
            $state = 'starting';
        }

        $rooms = [];
        $now = self::nowMs();
        foreach ((array) ($data['rooms'] ?? []) as $room) {
            if (!is_array($room) || ($room['expiresAt'] ?? 0) < $now) {
                continue;
            }
            $rooms[] = $room;
        }

        return [
            'protocol' => self::VERSION,
            'network' => [
                'state' => $state,
                'available' => $state === 'available' ? true : ($state === 'unavailable' ? false : null),
                'label' => (string) ($data['network']['label'] ?? ''),
                'host' => (string) ($data['network']['host'] ?? ''),
                'broadcast' => (string) ($data['network']['broadcast'] ?? ''),
                'error' => isset($data['network']['error']) ? (string) $data['network']['error'] : null,
                'checkedAt' => (int) ($data['network']['checkedAt'] ?? $updatedAt),
            ],
            'rooms' => $rooms,
            'updatedAt' => $updatedAt,
        ];
    }

    public static function writeState(array $state): bool
    {
        $path = self::stateFile();
        $dir = dirname($path);
        if (!is_dir($dir) && !@mkdir($dir, 0775, true) && !is_dir($dir)) {
            return false;
        }

        $state['protocol'] = self::VERSION;
        $state['updatedAt'] = self::nowMs();
        $json = json_encode($state, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
        if ($json === false) {
            return false;
        }

        return @file_put_contents($path, $json, LOCK_EX) !== false;
    }

    public static function encodeAnnouncement(array $announcement): string
    {
        $json = json_encode($announcement, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
        if (!is_string($json) || strlen($json) > self::MAX_PACKET_BYTES) {
            return '';
        }
        return $json;
    }

    /**
     * Valida o datagrama recebido. O remetente precisa ser exatamente o host
     * anunciado, e cada codigo precisa apontar para esse mesmo host/porta.
     *
     * @return array{instanceId:string,sentAt:int,host:string,port:int,rooms:array<int,array<string,mixed>>,receivedAt:int}|null
     */
    public static function decodeAnnouncement(string $raw, string $senderIp): ?array
    {
        if ($raw === '' || strlen($raw) > self::MAX_PACKET_BYTES) {
            return null;
        }

        try {
            $data = json_decode($raw, true, 16, JSON_THROW_ON_ERROR);
        } catch (Throwable $e) {
            return null;
        }
        if (!is_array($data)
            || ($data['magic'] ?? '') !== self::MAGIC
            || (int) ($data['protocol'] ?? 0) !== self::VERSION
        ) {
            return null;
        }

        $instanceId = strtolower(trim((string) ($data['instanceId'] ?? '')));
        if (preg_match('/^[a-f0-9]{32}$/', $instanceId) !== 1) {
            return null;
        }

        $host = trim((string) ($data['host'] ?? ''));
        $sender = trim($senderIp);
        if (filter_var($host, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) === false
            || filter_var($sender, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) === false
            || $host !== $sender
            || !RoomCode::isShareableIpv4($host)
        ) {
            return null;
        }

        $port = (int) ($data['port'] ?? 0);
        if ($port !== RoomCode::PORT) {
            return null;
        }

        $rooms = [];
        $seen = [];
        foreach ((array) ($data['rooms'] ?? []) as $room) {
            if (count($rooms) >= self::MAX_ROOMS || !is_array($room)) {
                break;
            }
            $code = strtoupper(trim((string) ($room['code'] ?? '')));
            $decoded = RoomCode::decode($code);
            if (!$decoded || $decoded['host'] !== $host || (int) $decoded['port'] !== $port) {
                continue;
            }
            if (isset($seen[$code])) {
                continue;
            }

            $id = (int) ($room['id'] ?? 0);
            $max = (int) ($room['maxParticipants'] ?? 0);
            $participants = (int) ($room['participants'] ?? 0);
            $name = trim((string) ($room['name'] ?? ''));
            $name = preg_replace('/[\x00-\x1F\x7F]/u', ' ', $name) ?? '';
            $name = trim(preg_replace('/\s+/u', ' ', $name) ?? '');
            if ($id <= 0 || $max < 2 || $max > 10 || $participants < 0 || $participants > $max || $name === '') {
                continue;
            }
            if (function_exists('mb_substr')) {
                $name = mb_substr($name, 0, 100, 'UTF-8');
            } else {
                $name = substr($name, 0, 100);
            }
            if ($name === '') {
                continue;
            }

            $seen[$code] = true;
            $rooms[] = [
                'id' => $id,
                'code' => $code,
                'name' => $name,
                'participants' => $participants,
                'maxParticipants' => $max,
            ];
        }

        return [
            'instanceId' => $instanceId,
            'sentAt' => (int) ($data['sentAt'] ?? 0),
            'host' => $host,
            'port' => $port,
            'rooms' => $rooms,
            'receivedAt' => self::nowMs(),
        ];
    }
}
