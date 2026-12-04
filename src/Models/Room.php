<?php
/**
 * Gaming Calls Platform - Room Model
 */

namespace GamingCalls\Models;

use GamingCalls\Database\Database;
use GamingCalls\Config\Config;
use GamingCalls\Support\RoomCode;
use GamingCalls\Support\Url;

class Room
{
    public readonly int $id;
    public readonly string $name;
    public readonly string $inviteCode;
    public readonly string $creatorSessionId;
    public readonly int $maxParticipants;
    public readonly ?array $settings;
    public readonly string $createdAt;
    public readonly string $updatedAt;
    public readonly ?string $expiresAt;
    public readonly bool $isActive;
    public readonly bool $isLocked;

    public function __construct(array $data)
    {
        $this->id = (int)$data['id'];
        $this->name = $data['name'];
        $this->inviteCode = $data['invite_code'];
        $this->creatorSessionId = $data['creator_session_id'];
        $this->maxParticipants = (int)$data['max_participants'];
        $this->settings = $data['settings'] ? json_decode($data['settings'], true) : null;
        $this->createdAt = $data['created_at'];
        $this->updatedAt = $data['updated_at'];
        $this->expiresAt = $data['expires_at'];
        $this->isActive = (bool)$data['is_active'];
        // Coluna criada pela migracao; ausente em SELECTs antigos
        $this->isLocked = (bool)($data['is_locked'] ?? false);
    }

    public static function create(string $name, string $creatorSessionId, array $options = []): self
    {
        $db = Database::getInstance();
        $maxParticipants = $options['max_participants'] ?? Config::get('room.max_participants', 10);
        $settings = $options['settings'] ?? null;
        $expiresAt = $options['expires_at'] ?? null;

        // O codigo antigo era aleatorio e so existia no banco local. O codigo
        // novo carrega o IPv4 compartilhavel do host, permitindo que outro
        // computador resolva a sala sem um registro central.
        $hostAddress = $options['host_address'] ?? Url::hostAddress();
        $hostPort = null;
        $hostScheme = null;

        if (is_string($hostAddress) && RoomCode::isShareableIpv4($hostAddress)) {
            do {
                $inviteCode = RoomCode::generate($hostAddress);
            } while (!self::isInviteCodeUnique($inviteCode));
            $hostPort = RoomCode::PORT;
            $hostScheme = RoomCode::SCHEME;
        } else {
            $hostAddress = null;
            do {
                $inviteCode = self::generateInviteCode();
            } while (!self::isInviteCodeUnique($inviteCode));
        }

        $stmt = $db->prepare(
            "INSERT INTO `rooms` (`name`, `invite_code`, `creator_session_id`, `max_participants`, `settings`, `expires_at`, `host_address`, `host_port`, `host_scheme`) 
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
        );
        $stmt->execute([
            $name,
            $inviteCode,
            $creatorSessionId,
            $maxParticipants,
            $settings ? json_encode($settings) : null,
            $expiresAt,
            $hostAddress,
            $hostPort,
            $hostScheme,
        ]);

        $roomId = (int)$db->lastInsertId();
        return self::findById($roomId);
    }

    public static function findById(int $id): ?self
    {
        $db = Database::getInstance();
        $stmt = $db->prepare("SELECT * FROM `rooms` WHERE `id` = ?");
        $stmt->execute([$id]);
        $row = $stmt->fetch();
        return $row ? new self($row) : null;
    }

    public static function findByInviteCode(string $inviteCode): ?self
    {
        $db = Database::getInstance();
        $stmt = $db->prepare("SELECT * FROM `rooms` WHERE `invite_code` = ? AND `is_active` = 1");
        $stmt->execute([strtoupper($inviteCode)]);
        $row = $stmt->fetch();
        return $row ? new self($row) : null;
    }

    public static function findByCreatorSession(string $sessionId): array
    {
        $db = Database::getInstance();
        $stmt = $db->prepare("SELECT * FROM `rooms` WHERE `creator_session_id` = ? AND `is_active` = 1 ORDER BY `created_at` DESC");
        $stmt->execute([$sessionId]);
        $rows = $stmt->fetchAll();
        return array_map(fn($row) => new self($row), $rows);
    }

    public static function generateInviteCode(int $length = null, string $chars = null): string
    {
        $length = $length ?? Config::get('room.invite_code_length', 8);
        $chars = $chars ?? Config::get('room.invite_code_chars', 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789');
        $code = '';
        $max = strlen($chars) - 1;
        for ($i = 0; $i < $length; $i++) {
            $code .= $chars[random_int(0, $max)];
        }
        return $code;
    }

    public static function isInviteCodeUnique(string $code): bool
    {
        $db = Database::getInstance();
        $stmt = $db->prepare("SELECT 1 FROM `rooms` WHERE `invite_code` = ?");
        $stmt->execute([$code]);
        return !$stmt->fetch();
    }

    public function update(array $data): bool
    {
        // creator_session_id entra aqui porque o host pode transferir o papel.
        $allowed = ['name', 'max_participants', 'settings', 'expires_at', 'is_active', 'is_locked', 'creator_session_id'];
        $fields = [];
        $values = [];

        foreach ($data as $key => $value) {
            if (in_array($key, $allowed, true)) {
                $fields[] = "`$key` = ?";
                $values[] = $value === null ? null : (is_array($value) ? json_encode($value) : $value);
            }
        }

        if (empty($fields)) {
            return false;
        }

        $values[] = $this->id;
        $db = Database::getInstance();
        $stmt = $db->prepare("UPDATE `rooms` SET " . implode(', ', $fields) . " WHERE `id` = ?");
        return $stmt->execute($values);
    }

    public function deactivate(): bool
    {
        return $this->update(['is_active' => false]);
    }

    /**
     * Exclui a sala somente se não houver participantes ativos. O lock da linha
     * serializa esta verificação com Participant::create(), evitando que um join
     * simultâneo fique órfão ou que uma sala ocupada seja apagada.
     * Retorna true quando a sala foi excluída (ou já não existia).
     */
    public static function deleteIfNoActiveParticipants(int $roomId): bool
    {
        $db = Database::getInstance();
        $db->beginTransaction();
        try {
            $roomStmt = $db->prepare("SELECT `id` FROM `rooms` WHERE `id` = ? FOR UPDATE");
            $roomStmt->execute([$roomId]);
            if (!$roomStmt->fetch()) {
                $db->commit();
                return true;
            }

            $activeStmt = $db->prepare("SELECT COUNT(*) FROM `room_participants` WHERE `room_id` = ? AND `is_active` = 1");
            $activeStmt->execute([$roomId]);
            if ((int)$activeStmt->fetchColumn() > 0) {
                $db->commit();
                return false;
            }

            $deleteStmt = $db->prepare("DELETE FROM `rooms` WHERE `id` = ?");
            $deleteStmt->execute([$roomId]);
            $deleted = $deleteStmt->rowCount() > 0;
            $db->commit();
            return $deleted;
        } catch (\Throwable $e) {
            if ($db->inTransaction()) {
                $db->rollBack();
            }
            throw $e;
        }
    }

    public function getActiveParticipantCount(): int
    {
        $db = Database::getInstance();
        $stmt = $db->prepare("SELECT COUNT(*) FROM `room_participants` WHERE `room_id` = ? AND `is_active` = 1");
        $stmt->execute([$this->id]);
        return (int)$stmt->fetchColumn();
    }

    /**
     * Salas ativas e destravadas que este host pode anunciar. O contador vem na
     * mesma consulta para o daemon nao fazer N+1 a cada anuncio.
     *
     * Passar '' desliga o filtro de IP: a API local usa isso para listar todas
     * as salas deste banco, inclusive quando o IP gravado veio de outra
     * interface ou de uma versao anterior. Salas vazias antigas (host que caiu
     * antes de entrar) ficam de fora; as recem-criadas continuam visiveis pelo
     * tempo necessario para o host abrir a sala.
     *
     * @return array<int,array<string,mixed>>
     */
    public static function findDiscoverableByHost(string $hostAddress): array
    {
        $db = Database::getInstance();
        $sql = "SELECT r.*,
                       (SELECT COUNT(*) FROM `room_participants` p
                         WHERE p.`room_id` = r.`id` AND p.`is_active` = 1) AS active_participants
                  FROM `rooms` r
                 WHERE r.`is_active` = 1
                   AND r.`is_locked` = 0
                   AND (r.`expires_at` IS NULL OR r.`expires_at` > NOW())";
        $params = [];
        if ($hostAddress !== '') {
            $sql .= " AND r.`host_address` = ?";
            $params[] = $hostAddress;
        }
        $sql .= " HAVING active_participants > 0
                       OR r.`created_at` > DATE_SUB(NOW(), INTERVAL 45 SECOND)
                  ORDER BY r.`created_at` ASC";

        $stmt = $db->prepare($sql);
        $stmt->execute($params);
        return $stmt->fetchAll();
    }

    public function canJoin(): bool
    {
        if (!$this->isActive) {
            return false;
        }
        if ($this->expiresAt && strtotime($this->expiresAt) < time()) {
            return false;
        }
        if ($this->isLocked) {
            return false;
        }
        return $this->getActiveParticipantCount() < $this->maxParticipants;
    }

    public function toArray(): array
    {
        return [
            'id' => $this->id,
            'name' => $this->name,
            'invite_code' => $this->inviteCode,
            'creator_session_id' => $this->creatorSessionId,
            'max_participants' => $this->maxParticipants,
            'settings' => $this->settings,
            'created_at' => $this->createdAt,
            'updated_at' => $this->updatedAt,
            'expires_at' => $this->expiresAt,
            'is_active' => $this->isActive,
            'is_locked' => $this->isLocked,
            'participant_count' => $this->getActiveParticipantCount(),
        ];
    }
}