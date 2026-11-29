<?php
/**
 * Verificacao local usada pelo start-host e pelo launcher.
 * Nao e uma rota publica: executa somente em CLI e nao imprime credenciais.
 */

if (PHP_SAPI !== 'cli') {
    http_response_code(404);
    exit(1);
}

require_once __DIR__ . '/../vendor/autoload.php';

use GamingCalls\Config\Config;

try {
    Config::load(__DIR__ . '/../config/config.php');
    $database = Config::get('database');
    $dsn = sprintf(
        'mysql:host=%s;port=%d;dbname=%s;charset=%s',
        $database['host'],
        (int) $database['port'],
        $database['database'],
        $database['charset']
    );
    $pdo = new PDO($dsn, $database['username'], $database['password'], [
        PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        PDO::ATTR_TIMEOUT => 5,
    ]);
    $pdo->query('SELECT 1')->fetchColumn();
    $tables = $pdo->query("SHOW TABLES LIKE 'rooms'")->fetchAll(PDO::FETCH_COLUMN);
    if (!$tables) {
        throw new RuntimeException('A tabela rooms nao existe.');
    }
    echo "OK\n";
    exit(0);
} catch (Throwable $e) {
    fwrite(STDERR, 'Falha na verificacao do banco: ' . $e->getMessage() . PHP_EOL);
    exit(1);
}
