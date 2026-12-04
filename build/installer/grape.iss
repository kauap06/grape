; Grape - instalador Inno Setup
; Compile com build\installer.ps1. Os caminhos abaixo são relativos a este arquivo.

#define MyAppName "Grape"
#define MyAppPublisher "Grape"
#define MyAppExeName "Grape.exe"
#define MyAppId "{{5B4C7C2E-6F5D-4B8A-9E1A-2D7F3C6B9A10}}"

#ifndef MyAppVersion
  #define MyAppVersion "2.1.0"
#endif
#ifndef PayloadDir
  #define PayloadDir "..\..\dist\Grape"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
#ifndef Compression
  #define Compression "lzma2/max"
#endif

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppCopyright={#MyAppPublisher}
VersionInfoVersion={#MyAppVersion}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription=Instalador do Grape
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}
DefaultDirName={localappdata}\Grape\app
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableStartupPrompt=yes
DirExistsWarning=no
UsePreviousAppDir=yes
UsePreviousGroup=yes
UsePreviousTasks=yes
AllowNoIcons=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=GrapeSetup-{#MyAppVersion}
SetupIconFile=assets\grape.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression={#Compression}
SolidCompression=yes
WizardStyle=modern dynamic
WizardImageFile=assets\wizard-large.bmp,assets\wizard-large@2x.bmp
WizardSmallImageFile=assets\wizard-small.bmp,assets\wizard-small@2x.bmp
CloseApplications=yes
RestartApplications=no
SetupLogging=yes

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Messages]
SetupAppTitle=Grape
SetupWindowTitle=%1 - Instalador
UninstallAppTitle=Grape
UninstallAppFullTitle=Desinstalar o Grape
WelcomeLabel1=Bem-vindo
WelcomeLabel2=Vamos preparar o Grape.
WizardSelectDir=Destino
SelectDirDesc=Onde o Grape vai ficar.
SelectDirLabel3=O Grape será instalado nesta pasta.
SelectDirBrowseLabel=Clique em Avançar para continuar.
WizardSelectTasks=Atalhos
SelectTasksDesc=Onde o Grape deve aparecer.
SelectTasksLabel2=Escolha os atalhos.
WizardReady=Pronto
ReadyLabel1=O Grape está pronto para ser instalado.
ReadyLabel2a=Clique em Instalar para começar.
ReadyLabel2b=Clique em Instalar para começar.
WizardPreparing=Preparando
PreparingDesc=Preparando o Grape.
WizardInstalling=Instalando
InstallingLabel=Instalando o Grape...
FinishedHeadingLabel=Grape instalado
FinishedLabel=O Grape está pronto.
FinishedLabelNoIcons=O Grape está pronto.
ClickFinish=Clique em Concluir.
ClickNext=Clique em Avançar.
RunEntryExec=Executar %1

[Tasks]
Name: "desktopicon"; Description: "Atalho na área de trabalho"; GroupDescription: "Atalhos:"; Flags: unchecked

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; Excludes: "LEIA-ME.txt,BUILD-INFO.txt,composer.json,composer.lock"
Source: "assets\stop-running.ps1"; DestDir: "{tmp}"; Flags: dontcopy

[Dirs]
Name: "{app}\data"; Flags: uninsneveruninstall
Name: "{app}\data\sessions"; Flags: uninsneveruninstall
Name: "{app}\logs"; Flags: uninsneveruninstall

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\{#MyAppExeName}"; Comment: "Abrir o Grape"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\{#MyAppExeName}"; Comment: "Abrir o Grape"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Abrir o Grape"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent

[Code]
procedure ConfigureFirewall;
var
  ResultCode: Integer;
begin
  { As regras antigas sao recriadas para nao acumular duplicatas. }
  Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name="Grape TCP 8443"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="Grape TCP 8443" dir=in action=allow protocol=TCP localport=8443 profile=any enable=yes', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name="Grape discovery UDP 45873"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="Grape discovery UDP 45873" dir=in action=allow protocol=UDP localport=45873 profile=any enable=yes', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    ConfigureFirewall;
    SaveStringToFile(ExpandConstant('{app}\.payload-version'), '{#MyAppVersion}' + #13#10, False);
  end;
end;

function StopRunningGrape(RootPath: String): Boolean;
var
  ScriptPath: String;
  PowerShell: String;
  Arguments: String;
  ResultCode: Integer;
begin
  Result := False;
  ExtractTemporaryFile('stop-running.ps1');
  ScriptPath := ExpandConstant('{tmp}\stop-running.ps1');
  if not FileExists(ScriptPath) then
  begin
    Log('O auxiliar stop-running.ps1 nao foi extraido.');
    exit;
  end;

  PowerShell := ExpandConstant('{sysnative}\WindowsPowerShell\v1.0\powershell.exe');
  if not FileExists(PowerShell) then
    PowerShell := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
  if not FileExists(PowerShell) then
  begin
    Log('Windows PowerShell nao encontrado para encerrar o Grape.');
    exit;
  end;

  Arguments := '-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' +
    ScriptPath + '" -Root "' + RootPath + '"';
  Log('Encerrando processos do Grape em ' + RootPath);
  if not Exec(PowerShell, Arguments, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    Log('Nao foi possivel executar o encerramento do Grape.');
    exit;
  end;

  Log('Encerramento do Grape terminou com codigo ' + IntToStr(ResultCode) + '.');
  Result := ResultCode = 0;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  NeedsRestart := False;
  Result := '';
  if not StopRunningGrape(ExpandConstant('{app}')) then
    Result := 'Não foi possível fechar o Grape que está em execução. Feche todas as janelas do Grape e tente novamente.';
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  if FindWindowByWindowName('Grape') <> 0 then
  begin
    MsgBox('Feche o Grape para continuar.', mbError, MB_OK);
    Result := False;
  end;
end;