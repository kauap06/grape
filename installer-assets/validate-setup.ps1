# ============================================================
#  Validacao completa do instalador Grape
#  - Navega por todas as paginas do assistente (interativo)
#  - Captura PrintWindow de cada pagina + amostra de pixels
#  - Instala de fato, testa upgrade silencioso e desinstalacao
# ============================================================
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr hWnd, EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr hWnd, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint msg, IntPtr wp, IntPtr lp, uint flags, uint timeout, out IntPtr result);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wp, IntPtr lp);
}
'@

$script:children = New-Object 'System.Collections.Generic.List[string]'
function Get-Children([IntPtr]$hwnd) {
  $script:children.Clear()
  $cb = [W+EnumProc]{ param($h,$l)
    $cn = New-Object System.Text.StringBuilder 256
    [W]::GetClassName($h,$cn,256) | Out-Null
    $tt = New-Object System.Text.StringBuilder 512
    [W]::GetWindowText($h,$tt,512) | Out-Null
    $rr = New-Object W+RECT
    [W]::GetWindowRect($h,[ref]$rr) | Out-Null
    $script:children.Add(('{0}|{1}|{2},{3}|{4}x{5}|{6}' -f $cn.ToString(), [W]::IsWindowVisible($h), $rr.Left, $rr.Top, ($rr.Right-$rr.Left), ($rr.Bottom-$rr.Top), $tt.ToString()))
    return $true
  }
  [W]::EnumChildWindows($hwnd,$cb,[IntPtr]::Zero) | Out-Null
  return $script:children
}

$BM_CLICK = 0x00F5
function Find-Child([IntPtr]$hwnd, [string]$class, [string]$text) {
  $rows = Get-Children $hwnd
  foreach ($row in $rows) {
    $p = $row -split '\|', 5
    if ($p[0] -eq $class -and $p[4] -like "*$text*") {
      # re-encontra o handle real comparando class+text
      $found = [IntPtr]::Zero
      $cb2 = [W+EnumProc]{ param($h,$l)
        $cn = New-Object System.Text.StringBuilder 256
        [W]::GetClassName($h,$cn,256) | Out-Null
        $tt = New-Object System.Text.StringBuilder 512
        [W]::GetWindowText($h,$tt,512) | Out-Null
        if ($cn.ToString() -eq $class -and $tt.ToString() -like "*$text*") { $script:foundH = $h; return $false }
        return $true
      }
      $script:foundH = [IntPtr]::Zero
      [W]::EnumChildWindows($hwnd,$cb2,[IntPtr]::Zero) | Out-Null
      return $script:foundH
    }
  }
  return [IntPtr]::Zero
}

function Capture-Page([IntPtr]$hwnd, [string]$name) {
  $r = New-Object W+RECT
  [W]::GetWindowRect($hwnd,[ref]$r) | Out-Null
  $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
  if ($w -le 0 -or $h -le 0) { return $null }
  $bmp = New-Object System.Drawing.Bitmap $w,$h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [W]::PrintWindow($hwnd,$hdc,2) | Out-Null
  $g.ReleaseHdc($hdc)
  $path = "C:\Users\kaua\Documents\grape-rust\installer-assets\shots\$name.png"
  $bmp.Save($path,[System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  return $path
}

function Sample([string]$png, [object[]]$points) {
  $bmp = [System.Drawing.Bitmap]::FromFile($png)
  $out = @()
  foreach ($p in $points) {
    if ($p[1] -lt $bmp.Width -and $p[2] -lt $bmp.Height) {
      $c = $bmp.GetPixel($p[1],$p[2])
      $out += ('{0}=({1},{2},{3})' -f $p[0],$c.R,$c.G,$c.B)
    }
  }
  $bmp.Dispose()
  return ($out -join '  ')
}

# ---------- localizar janela real do assistente ----------
function Find-WizardHandle {
  $tmpProcs = Get-Process -Name 'grape-setup-3.0.0.tmp' -ErrorAction SilentlyContinue
  foreach ($proc in $tmpProcs) {
    $script:tpid = [uint32]$proc.Id
    $script:res = New-Object 'System.Collections.Generic.List[long]'
    $cb = [W+EnumProc]{ param($h,$l)
      [uint32]$pid2 = 0
      [W]::GetWindowThreadProcessId($h,[ref]$pid2) | Out-Null
      if ($pid2 -eq $script:tpid -and [W]::IsWindowVisible($h)) {
        $cn = New-Object System.Text.StringBuilder 256
        [W]::GetClassName($h,$cn,256) | Out-Null
        if ($cn.ToString() -eq 'TWizardForm') { $script:res.Add([long]$h) }
      }
      return $true
    }
    [W]::EnumWindows($cb,[IntPtr]::Zero) | Out-Null
    if ($script:res.Count -gt 0) { return [IntPtr]$script:res[0] }
  }
  return [IntPtr]::Zero
}

function Wait-ChildText([IntPtr]$hwnd, [string]$class, [string]$text, [int]$timeoutSec) {
  $deadline = (Get-Date).AddSeconds($timeoutSec)
  while ((Get-Date) -lt $deadline) {
    $h = Find-Child $hwnd $class $text
    if ($h -ne [IntPtr]::Zero) { return $h }
    Start-Sleep -Milliseconds 300
  }
  return [IntPtr]::Zero
}

# ============================================================
$shots = 'C:\Users\kaua\Documents\grape-rust\installer-assets\shots'
New-Item -ItemType Directory -Force -Path $shots | Out-Null

Get-Process -Name 'grape-setup-3.0.0.tmp','grape-setup-3.0.0' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2

'[1] Abrindo instalador (interativo)...'
$launcher = Start-Process -FilePath 'C:\Users\kaua\Documents\grape-rust\dist\grape-setup-3.0.0.exe' -PassThru
$wizard = [IntPtr]::Zero
for ($i=0; $i -lt 60; $i++) {
  Start-Sleep -Milliseconds 500
  $wizard = Find-WizardHandle
  if ($wizard -ne [IntPtr]::Zero) { break }
}
if ($wizard -eq [IntPtr]::Zero) { throw 'Janela do assistente nao encontrada' }
'[2] Assistente encontrado: HWND=' + $wizard

# --- Pagina 1: Boas-vindas ---
$shot = Capture-Page $wizard '01-boas-vindas'
'[3] Boas-vindas pixels: ' + (Sample $shot @(@('sidebar',120,200),@('decor',100,460),@('conteudo',700,300),@('separador',700,531),@('btn-roxo',735,554),@('cancelar',285,554)))

# --- Avancar para Selecao de pasta ---
$btn = Find-Child $wizard 'TNewButton' 'Seguinte'
[W]::SendMessage($btn,$BM_CLICK,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 900
$shot = Capture-Page $wizard '02-pasta'
'[4] Pasta pixels: ' + (Sample $shot @(@('titulo',700,120),@('edit-dir',700,210),@('btn-roxo',735,554),@('disk-space',700,510)))

# --- Avancar para Grupo do menu iniciar ---
$btn = Find-Child $wizard 'TNewButton' 'Seguinte'
[W]::SendMessage($btn,$BM_CLICK,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 900
$shot = Capture-Page $wizard '03-menu-iniciar'
'[5] Menu iniciar pixels: ' + (Sample $shot @(@('titulo',700,120),@('noicons',700,260),@('btn-roxo',735,554)))

# --- Avancar para Tarefas ---
$btn = Find-Child $wizard 'TNewButton' 'Seguinte'
[W]::SendMessage($btn,$BM_CLICK,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 900
$shot = Capture-Page $wizard '04-tarefas'
'[6] Tarefas pixels: ' + (Sample $shot @(@('titulo',700,120),@('btn-roxo',735,554)))

# --- Avancar para Pronto para instalar ---
$btn = Find-Child $wizard 'TNewButton' 'Seguinte'
[W]::SendMessage($btn,$BM_CLICK,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 900
$shot = Capture-Page $wizard '05-pronto'
'[7] Pronto pixels: ' + (Sample $shot @(@('titulo',700,120),@('memo',700,220),@('btn-roxo',735,554)))

# --- Instalar ---
$btn = Find-Child $wizard 'TNewButton' 'Instalar'
if ($btn -eq [IntPtr]::Zero) { throw 'Botao Instalar nao encontrado na pagina Pronto' }
[W]::SendMessage($btn,$BM_CLICK,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
$shot = Capture-Page $wizard '06-instalando'
'[8] Instalando pixels: ' + (Sample $shot @(@('titulo',700,120),@('status',700,470),@('progresso',700,500)))

# --- Aguardar conclusao ---
$finishBtn = Wait-ChildText $wizard 'TNewButton' 'Concluir' 120
if ($finishBtn -eq [IntPtr]::Zero) { throw 'Pagina de conclusao nao apareceu' }
$shot = Capture-Page $wizard '07-conclusao'
'[9] Conclusao pixels: ' + (Sample $shot @(@('titulo-grande',700,130),@('texto',700,200),@('btn-roxo',735,554),@('radio-sim',660,300),@('runlist',700,350)))

# --- Fechar (WM_CLOSE = Concluir; evita iniciar o app depois) ---
$grapeBefore = Get-Process -Name 'grape' -ErrorAction SilentlyContinue
[W]::PostMessage($wizard,0x0010,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
Start-Sleep -Seconds 4
Get-Process -Name 'grape' -ErrorAction SilentlyContinue | Where-Object { $null -eq $grapeBefore } | Stop-Process -Force -ErrorAction SilentlyContinue

# --- Verificar arquivos instalados ---
$dir = "$env:LOCALAPPDATA\Grape"
Start-Sleep -Seconds 2
$exe = Join-Path $dir 'grape.exe'
$exeOk = Test-Path $exe
$fe = if ($exeOk) { (Get-Item $exe).Length } else { 0 }
'[10] Instalado em ' + $dir + ': grape.exe=' + $exeOk + ' (' + $fe + ' bytes)'
$unins = Test-Path (Join-Path $dir 'unins000.exe')
'[11] Desinstalador presente: ' + $unins

# ============================================================
#  Teste de atualizacao silenciosa (reinstalar por cima)
# ============================================================
'[12] Reinstalacao silenciosa (upgrade)...'
$p = Start-Process -FilePath 'C:\Users\kaua\Documents\grape-rust\dist\grape-setup-3.0.0.exe' -ArgumentList '/VERYSILENT','/NORESTART','/SUPPRESSMSGBOXES' -PassThru -Wait
'[13] ExitCode upgrade=' + $p.ExitCode + ' | grape.exe ainda presente: ' + (Test-Path $exe)

# ============================================================
#  Desinstalacao silenciosa
# ============================================================
'[14] Desinstalando...'
$un = Join-Path $dir 'unins000.exe'
$p2 = Start-Process -FilePath $un -ArgumentList '/VERYSILENT','/NORESTART','/SUPPRESSMSGBOXES' -PassThru -Wait
Start-Sleep -Seconds 3
'[15] ExitCode desinstalacao=' + $p2.ExitCode + ' | pasta ainda existe: ' + (Test-Path $dir)

'[16] VALIDACAO CONCLUIDA'