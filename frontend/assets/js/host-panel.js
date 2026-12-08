/**
 * Grape - painel de hospedagem.
 *
 * Mostra qual interface será usada nos convites (Radmin VPN primeiro, mas o
 * host pode escolher outra), a porta HTTPS e os detalhes da descoberta local.
 */
import { API, Logger, Toast } from './utils.js';

const elements = {};

document.addEventListener('DOMContentLoaded', () => {
  elements.status = document.getElementById('host-status');
  elements.statusTitle = document.getElementById('host-status-title');
  elements.statusDetail = document.getElementById('host-status-detail');
  elements.refresh = document.getElementById('host-refresh-btn');
  elements.address = document.getElementById('host-address');
  elements.hint = document.getElementById('host-hint');
  elements.details = document.getElementById('host-details');
  elements.url = document.getElementById('host-url');
  elements.port = document.getElementById('host-port');
  elements.networks = document.getElementById('host-networks');

  if (!elements.status) return;
  const localHost = ['localhost', '127.0.0.1', '::1', '[::1]'].includes(window.location.hostname);
  if (!localHost) {
    document.getElementById('host-panel')?.setAttribute('hidden', '');
    return;
  }
  elements.refresh?.addEventListener('click', () => loadHost(true));
  elements.address?.addEventListener('change', selectHost);
  loadHost(false);
});

function setStatus(state, title, detail) {
  if (!elements.status) return;
  elements.status.dataset.state = state;
  elements.statusTitle.textContent = title;
  elements.statusDetail.textContent = detail || '';
}

function render(data) {
  if (!data) {
    setStatus('error', 'Não foi possível verificar', 'O servidor local não respondeu');
    return;
  }
  const networks = Array.isArray(data.networks) ? data.networks : [];
  const selected = data.host || null;
  const configured = data.configured || '';
  renderOptions(networks, configured || (selected ? selected.address : ''));

  if (selected) {
    setStatus(
      'ok',
      selected.radmin ? 'Radmin VPN' : 'Rede local',
      selected.label + ' - ' + selected.address
    );
    elements.hint.textContent = selected.radmin
      ? 'Os convites usam o endereço do Radmin VPN. Os convidados precisam estar na mesma rede Radmin.'
      : 'Nenhum adaptador Radmin VPN foi detectado. Os convites usarão esta interface; para jogar pela internet, conecte-se ao Radmin VPN e escolha o adaptador correspondente.';
    elements.details.hidden = false;
    elements.url.textContent = selected.url;
    elements.port.textContent = String(data.port || '');
    elements.networks.textContent = networks
      .map((entry) => entry.label + ' (' + entry.address + ')')
      .join(' · ');
  } else {
    setStatus('warn', 'Sem endereço de rede', 'Conecte-se ao Radmin VPN ou a uma rede local');
    elements.hint.textContent = 'Não há nenhuma interface IPv4 disponível para gerar convites.';
    elements.details.hidden = true;
  }
}

function renderOptions(networks, value) {
  if (!elements.address) return;
  const current = elements.address.value;
  elements.address.textContent = '';

  const auto = document.createElement('option');
  auto.value = '';
  auto.textContent = 'Automático (Radmin VPN primeiro)';
  elements.address.appendChild(auto);

  for (const entry of networks) {
    const option = document.createElement('option');
    option.value = entry.address;
    option.textContent = (entry.radmin ? 'Radmin · ' : '') + entry.label + ' - ' + entry.address;
    elements.address.appendChild(option);
  }

  const available = networks.some((entry) => entry.address === value);
  elements.address.value = available ? value : '';
  if (current && available) elements.address.value = current;
}

async function loadHost(showToast) {
  if (elements.refresh) elements.refresh.disabled = true;
  setStatus('checking', 'Verificando…', '');
  try {
    const data = await API.get('/api/host/networks.php');
    render(data);
    if (showToast) Toast.success('Hospedagem atualizada');
  } catch (e) {
    Logger.warn('Host networks failed:', e);
    render(null);
    if (showToast) Toast.error(e.message || 'Não foi possível atualizar');
  } finally {
    if (elements.refresh) elements.refresh.disabled = false;
  }
}

async function selectHost() {
  if (!elements.address) return;
  elements.address.disabled = true;
  try {
    const data = await API.post('/api/host/select.php', { address: elements.address.value || '' });
    render(data);
    Toast.success('Endereço dos convites atualizado');
  } catch (e) {
    Logger.warn('Host select failed:', e);
    Toast.error(e.message || 'Não foi possível salvar o endereço');
    loadHost(false);
  } finally {
    elements.address.disabled = false;
  }
}
