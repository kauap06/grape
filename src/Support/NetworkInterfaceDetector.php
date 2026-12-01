<?php
/**
 * Grape - escolha do adaptador de rede usado pela descoberta local.
 *
 * Le metadados do Windows (Get-NetIPConfiguration) em vez de assumir o
 * primeiro adaptador ou uma faixa fixa. O Radmin VPN tem prioridade quando
 * esta ativo; depois disso, uma interface fisica com gateway e preferida.
 */

declare(strict_types=1);

namespace GamingCalls\Support;

final class NetworkInterfaceDetector
{
    /**
     * @return array{label:string,host:string,broadcast:string,prefix:int,interfaceIndex:int,description:string,peers:array<int,string>}|null
     */
    public static function detect(): ?array
    {
        $rows = self::readRows();
        $candidates = [];

        foreach ($rows as $row) {
            if (!is_array($row) || strcasecmp((string) ($row['status'] ?? ''), 'Up') !== 0) {
                continue;
            }

            $ip = trim((string) ($row['ip'] ?? ''));
            $prefix = (int) ($row['prefix'] ?? 0);
            if (!self::isUsableAddress($ip) || $prefix < 1 || $prefix > 30) {
                continue;
            }

            $alias = trim((string) ($row['alias'] ?? ''));
            $description = trim((string) ($row['description'] ?? ''));
            $identity = $alias . ' ' . $description;
            $gateway = trim((string) ($row['gateway'] ?? ''));
            $metric = (int) ($row['metric'] ?? 9999);
            $isRadmin = preg_match('/radmin/i', $identity) === 1;

            // Descoberta e' estritamente local: fora do Radmin, so aceitamos
            // faixas privadas/CGNAT. Nunca anunciamos em uma rede publica.
            if (!$isRadmin && !self::isPrivateAddress($ip)) {
                continue;
            }

            $score = 0;
            if ($isRadmin) {
                $score += 1000;
            }
            if ($gateway !== '' && filter_var($gateway, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) !== false) {
                $score += 40;
            }
            if (preg_match('/virtual|vpn|tap|tun|hyper-v|vmware|virtualbox|loopback|bluetooth/i', $identity) !== 1) {
                $score += 20;
            }
            $score -= min(30, intdiv(max(0, $metric), 100));

            $mask = self::mask($prefix);
            $network = (ip2long($ip) & $mask) & 0xFFFFFFFF;
            $broadcast = long2ip(($network | (~$mask & 0xFFFFFFFF)) & 0xFFFFFFFF);

            $peers = [];
            foreach ((array) ($row['neighbors'] ?? []) as $neighbor) {
                $peer = trim((string) $neighbor);
                if (self::isUsableAddress($peer)
                    && $peer !== $ip
                    && $peer !== $broadcast
                    && self::sameSubnet($peer, $ip, $prefix)
                ) {
                    $peers[$peer] = true;
                }
            }

            $candidates[] = [
                'label' => self::shortLabel($alias !== '' ? $alias : $description),
                'host' => $ip,
                'broadcast' => $broadcast,
                'prefix' => $prefix,
                'interfaceIndex' => (int) ($row['interfaceIndex'] ?? 0),
                'description' => $description,
                'peers' => array_keys($peers),
                'score' => $score,
            ];
        }

        if ($candidates === []) {
            return null;
        }

        usort($candidates, static function (array $a, array $b): int {
            if ($a['score'] !== $b['score']) {
                return $b['score'] <=> $a['score'];
            }
            return strcmp($a['label'], $b['label']);
        });

        unset($candidates[0]['score']);
        $selected = $candidates[0];
        $selected['peers'] = array_slice(array_values(array_unique($selected['peers'])), 0, 64);
        return $selected;
    }

    public static function sameSubnet(string $ip, string $self, int $prefix): bool
    {
        $a = ip2long($ip);
        $b = ip2long($self);
        if ($a === false || $b === false || $prefix < 0 || $prefix > 32) {
            return false;
        }
        $mask = self::mask($prefix);
        return (($a & $mask) === ($b & $mask));
    }

    private static function mask(int $prefix): int
    {
        if ($prefix <= 0) {
            return 0;
        }
        if ($prefix >= 32) {
            return 0xFFFFFFFF;
        }
        return (0xFFFFFFFF << (32 - $prefix)) & 0xFFFFFFFF;
    }

    private static function isPrivateAddress(string $ip): bool
    {
        $long = ip2long($ip);
        if ($long === false) {
            return false;
        }
        $first = ($long >> 24) & 0xFF;
        $second = ($long >> 16) & 0xFF;
        if ($first === 10) {
            return true;
        }
        if ($first === 172 && $second >= 16 && $second <= 31) {
            return true;
        }
        if ($first === 192 && $second === 168) {
            return true;
        }
        // CGNAT (100.64.0.0/10) e' usado por algumas VPNs locais.
        return $first === 100 && $second >= 64 && $second <= 127;
    }

    private static function isUsableAddress(string $ip): bool
    {
        if (filter_var($ip, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) === false) {
            return false;
        }
        $long = ip2long($ip);
        if ($long === false) {
            return false;
        }
        $first = ($long >> 24) & 0xFF;
        $second = ($long >> 16) & 0xFF;
        if ($first === 0 || $first === 127 || $first >= 224) {
            return false;
        }
        return !($first === 169 && $second === 254);
    }

    private static function shortLabel(string $value): string
    {
        $value = trim(preg_replace('/\s+/u', ' ', $value) ?? '');
        if ($value === '') {
            return 'Rede local';
        }
        if (function_exists('mb_substr')) {
            return mb_substr($value, 0, 48, 'UTF-8');
        }
        return substr($value, 0, 48);
    }

    /**
     * @return array<int,array<string,mixed>>
     */
    private static function readRows(): array
    {
        $override = getenv('GRAPE_NETWORK_INTERFACES_FILE');
        if (is_string($override) && trim($override) !== '' && is_readable($override)) {
            $raw = (string) file_get_contents($override);
        } else {
            $raw = self::runPowerShell();
        }

        $raw = preg_replace('/^\xEF\xBB\xBF/', '', $raw) ?? $raw;
        if (trim($raw) === '') {
            return [];
        }

        $decoded = json_decode($raw, true);
        if (is_array($decoded) && isset($decoded['ip'])) {
            $decoded = [$decoded];
        }
        return is_array($decoded) ? $decoded : [];
    }

    private static function runPowerShell(): string
    {
        if (!function_exists('proc_open')) {
            return '';
        }

        $script = dirname(__DIR__, 2) . DIRECTORY_SEPARATOR . 'bin' . DIRECTORY_SEPARATOR . 'network-interfaces.ps1';
        if (!is_readable($script)) {
            return '';
        }

        $command = [
            'powershell.exe',
            '-NoProfile',
            '-NonInteractive',
            '-WindowStyle', 'Hidden',
            '-ExecutionPolicy', 'Bypass',
            '-File', $script,
        ];
        $descriptors = [
            1 => ['pipe', 'w'],
            2 => ['pipe', 'w'],
        ];
        $pipes = [];
        $process = @proc_open($command, $descriptors, $pipes, null, null, ['bypass_shell' => true]);
        if (!is_resource($process)) {
            return '';
        }

        $stdout = stream_get_contents($pipes[1]);
        fclose($pipes[1]);
        fclose($pipes[2]);
        $status = proc_close($process);
        return $status === 0 && is_string($stdout) ? $stdout : '';
    }
}
