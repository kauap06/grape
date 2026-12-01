<?php
/**
 * Grape - imprime o IPv4 escolhido para compartilhar a rede.
 * Usado pelo start-host.bat; o daemon refaz a mesma deteccao com metadados.
 */

declare(strict_types=1);

if (PHP_SAPI !== 'cli') {
    exit;
}

require_once dirname(__DIR__) . DIRECTORY_SEPARATOR . 'vendor' . DIRECTORY_SEPARATOR . 'autoload.php';

use GamingCalls\Support\NetworkInterfaceDetector;

$network = NetworkInterfaceDetector::detect();
if (is_array($network) && !empty($network['host'])) {
    echo $network['host'];
}
