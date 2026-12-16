; ============================================================
;  Grape - Instalador (Inno Setup 6)
;  Compile: ISCC.exe installer.iss
;  Gera dist\grape-setup-3.0.0.exe
; ============================================================

#define AppName "Grape"
#define AppVersion "3.0.0"
#define AppPublisher "Grape"
#define AppExeName "grape.exe"
#define SourceDir "dist\grape-portable"
#define OutputDir "dist"
#define OutputBaseFilename "grape-setup-3.0.0"
#define AssetsDir "installer-assets"

[Setup]
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppCopyright=Copyright (C) 2024-2026 Grape
AppComments=Salas de voz, video, tela e chat direto entre os participantes
VersionInfoVersion={#AppVersion}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Setup
DefaultDirName={localappdata}\Grape
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExeName}
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile={#AssetsDir}\grape.ico
WizardStyle=modern dark
WizardBackColor=#0D0C12
WizardImageBackColor=#0D0C12
WizardSizePercent=100
WizardImageFile={#AssetsDir}\sidebar.bmp
WizardSmallImageFile={#AssetsDir}\logo.bmp
WizardImageStretch=yes
WizardResizable=no
Compression=lzma2/max
SolidCompression=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
DisableWelcomePage=no
AllowNoIcons=yes
LicenseFile=LICENSE
UsePreviousAppDir=yes
UsePreviousTasks=yes
ChangesAssociations=no
AppMutex=GrapeDesktopApp


[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\icon.ico"; DestDir: "{app}"; DestName: "grape.ico"; Flags: ignoreversion
Source: "{#AssetsDir}\sidebar.bmp"; Flags: dontcopy
Source: "{#AssetsDir}\welcome.bmp"; Flags: dontcopy
Source: "{#AssetsDir}\ready.bmp"; Flags: dontcopy
Source: "{#AssetsDir}\logo-square.bmp"; Flags: dontcopy
Source: "{#AssetsDir}\btn-primary.bmp"; Flags: dontcopy

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\grape.ico"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\grape.ico"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

; ============================================================
;  Grape - instalador (Inno Setup 6)
;  Compile: ISCC.exe installer.iss   ->   dist\grape-setup-3.0.0.exe
;  O tema e aplicado por Pascal Script sobre o assistente nativo:
;  nenhuma pagina, comando ou codigo de saida e reimplementado.
; ============================================================
[Code]
const
  BM_CLICK    = $00F5;
  CLR_BG      = $120C0D;  // #0D0C12 fundo
  CLR_BORDER  = $2C2024;  // #24202C bordas discretas
  CLR_PURPLE  = $E82F79;  // #792FE8 acao principal
  CLR_VIOLET  = $FF3F96;  // #963FFF acao principal em destaque
  CLR_STEP_ON = $FF3F96;  // #963FFF etapa concluida
  CLR_MUTE    = $80666E;  // #80666E etapa futura
  CLR_TEXT    = $FFFFFF;  // texto principal
  CLR_DIM     = $B4A4A9;  // #A9A4B4 texto secundario
  CLR_MUTE_TX = $6E6680;  // #80666E texto apagado

var
  AssetDir: String;
  Sidebar, NextOverlay: TPanel;
  SidebarLogo: TBitmapImage;
  BrandLabel, TagLabel, VersionLabel, StepsCaption: TLabel;
  StepDot, StepName: array[1..3] of TLabel;
  StepLink: array[1..2] of TPanel;
  WelcomeShot, ReadyShot: TBitmapImage;
  TitleLabel, SubTitleLabel: TLabel;
  PurpleBtn: TBitmapImage;
  PurpleTxt: TLabel;

// ============================================================
//  Localizacao de controles por nome
//  Evita depender dos identificadores de pagina do Inno.
// ============================================================
function FindControl(AParent: TWinControl; const AName: String): TControl;
var
  I: Integer;
  Child: TControl;
begin
  Result := nil;
  if AParent = nil then
    Exit;
  for I := 0 to AParent.ControlCount - 1 do begin
    Child := AParent.Controls[I];
    if CompareText(Child.Name, AName) = 0 then begin
      Result := Child;
      Exit;
    end;
    if Child is TWinControl then begin
      Result := FindControl(TWinControl(Child), AName);
      if Result <> nil then
        Exit;
    end;
  end;
end;

function FindLabel(AParent: TWinControl; const AName: String): TLabel;
begin
  Result := TLabel(FindControl(AParent, AName));
end;

function FindPage(AName: String): TWinControl;
var
  I: Integer;
begin
  Result := nil;
  for I := 0 to WizardForm.InnerNotebook.PageCount - 1 do
    if CompareText(WizardForm.InnerNotebook.Pages[I].Name, AName) = 0 then begin
      Result := WizardForm.InnerNotebook.Pages[I];
      Exit;
    end;
end;

// ============================================================
//  Tipografia
// ============================================================
procedure SetFont(L: TLabel; ASize: Integer; ABold: Boolean; AColor: TColor);
begin
  if L = nil then
    Exit;
  L.Font.Name := 'Segoe UI';
  L.Font.Size := ASize;
  if ABold then
    L.Font.Style := [fsBold]
  else
    L.Font.Style := [];
  L.Font.Color := AColor;
end;

procedure StyleLabelByName(L: TLabel);
var
  N: String;
begin
  if L = nil then
    Exit;
  N := Uppercase(L.Name);
  if (N = 'TITLE') then
    SetFont(L, 17, True, CLR_TEXT)
  else if (N = 'SUBTITLE') then
    SetFont(L, 9, False, CLR_DIM)
  else if (N = 'WELCOMELABEL1') or (N = 'READYLABEL1') or (N = 'FINISHEDHEADINGLABEL') then
    SetFont(L, 18, True, CLR_TEXT)
  else if (N = 'WELCOMELABEL2') or (N = 'READYLABEL2') or (N = 'FINISHEDLABEL') then
    SetFont(L, 9, False, CLR_DIM)
  else if (N = 'LICENSELABEL1') then
    SetFont(L, 11, True, CLR_TEXT)
  else if (N = 'LICENSELABEL2') then
    SetFont(L, 8, False, CLR_MUTE_TX)
  else if (N = 'SELECTDIRLABEL') or (N = 'SELECTTASKSLABEL') or
          (N = 'SELECTSTARTMENUFOLDERLABEL') then
    SetFont(L, 11, True, CLR_TEXT)
  else if (N = 'SELECTDIRBROWSELABEL') or (N = 'SELECTSTARTMENUFOLDERBROWSELABEL') then
    SetFont(L, 9, False, CLR_DIM)
  else if (N = 'PREPARINGLABEL') then
    SetFont(L, 12, True, CLR_TEXT)
  else if (N = 'STATUSLABEL') then
    SetFont(L, 8, False, CLR_DIM)
  else if (N = 'FILENAMELABEL') then
    SetFont(L, 8, False, CLR_MUTE_TX)
  else
    SetFont(L, 9, False, CLR_DIM);
end;

procedure StyleControls(AControl: TWinControl);
var
  I: Integer;
  Child: TControl;
begin
  if AControl = nil then
    Exit;
  for I := 0 to AControl.ControlCount - 1 do begin
    Child := AControl.Controls[I];
    if Child is TLabel then
      StyleLabelByName(TLabel(Child))
    else if Child is TNewRadioButton then begin
      TNewRadioButton(Child).Font.Name := 'Segoe UI';
      TNewRadioButton(Child).Font.Size := 9;
      TNewRadioButton(Child).Font.Color := CLR_DIM;
    end
    else if Child is TNewCheckBox then begin
      TNewCheckBox(Child).Font.Name := 'Segoe UI';
      TNewCheckBox(Child).Font.Size := 9;
      TNewCheckBox(Child).Font.Color := CLR_DIM;
    end
    else if Child is TNewMemo then begin
      TNewMemo(Child).Font.Name := 'Segoe UI';
      TNewMemo(Child).Font.Size := 9;
      TNewMemo(Child).Font.Color := CLR_DIM;
    end
    else if Child is TNewCheckListBox then begin
      TNewCheckListBox(Child).Font.Name := 'Segoe UI';
      TNewCheckListBox(Child).Font.Size := 9;
    end
    else if Child is TButton then begin
      TButton(Child).Font.Name := 'Segoe UI';
      TButton(Child).Font.Size := 9;
      TButton(Child).Font.Color := CLR_DIM;
    end;
    if Child is TWinControl then
      StyleControls(TWinControl(Child));
  end;
end;

// ============================================================
//  Barra lateral
// ============================================================
function NewPanel(AParent: TWinControl; ALeft, ATop, AWidth, AHeight: Integer;
  AColor: TColor): TPanel;
begin
  Result := TPanel.Create(WizardForm);
  Result.Parent := AParent;
  Result.BevelOuter := bvNone;
  Result.ParentBackground := False;
  Result.TabStop := False;
  Result.Color := AColor;
  Result.SetBounds(ALeft, ATop, AWidth, AHeight);
end;

procedure BuildSidebar;
var
  I, W: Integer;
begin
  W := WizardForm.WizardBitmapImage.Width;
  SidebarLogo := TBitmapImage.Create(WizardForm);
  SidebarLogo.Parent := WizardForm;
  SidebarLogo.Stretch := True;
  SidebarLogo.BackColor := CLR_BG;
  SidebarLogo.Bitmap.LoadFromFile(AssetDir + '\logo-square.bmp');
  SidebarLogo.SetBounds(ScaleX(30), ScaleY(34), ScaleX(54), ScaleY(54));

  BrandLabel := TLabel.Create(WizardForm);
  BrandLabel.Parent := WizardForm;
  BrandLabel.AutoSize := False;
  BrandLabel.Transparent := True;
  BrandLabel.Caption := 'grape';
  SetFont(BrandLabel, 26, True, CLR_TEXT);
  BrandLabel.SetBounds(ScaleX(30), ScaleY(96), W - ScaleX(56), ScaleY(46));

  TagLabel := TLabel.Create(WizardForm);
  TagLabel.Parent := WizardForm;
  TagLabel.AutoSize := False;
  TagLabel.WordWrap := True;
  TagLabel.Transparent := True;
  TagLabel.Caption := 'Connect, play with' + #13#10 + 'people you like.';
  SetFont(TagLabel, 9, False, CLR_DIM);
  TagLabel.SetBounds(ScaleX(30), ScaleY(148), W - ScaleX(56), ScaleY(46));

  VersionLabel := TLabel.Create(WizardForm);
  VersionLabel.Parent := WizardForm;
  VersionLabel.AutoSize := True;
  VersionLabel.Transparent := True;
  VersionLabel.Caption := '';
  SetFont(VersionLabel, 8, False, CLR_MUTE_TX);
  VersionLabel.SetBounds(ScaleX(30), ScaleY(200), W - ScaleX(56), ScaleY(18));

  StepsCaption := TLabel.Create(WizardForm);
  StepsCaption.Parent := WizardForm;
  StepsCaption.AutoSize := True;
  StepsCaption.Transparent := True;
  StepsCaption.Caption := '';
  SetFont(StepsCaption, 7, True, CLR_MUTE_TX);
  StepsCaption.SetBounds(ScaleX(30), ScaleY(242), W - ScaleX(56), ScaleY(16));

  for I := 1 to 3 do begin
    StepDot[I] := TLabel.Create(WizardForm);
    StepDot[I].Parent := WizardForm;
    StepDot[I].AutoSize := True;
    StepDot[I].Transparent := True;
    StepDot[I].SetBounds(ScaleX(30), ScaleY(196) + (I - 1) * ScaleY(34), ScaleX(14), ScaleY(18));

    StepName[I] := TLabel.Create(WizardForm);
    StepName[I].Parent := WizardForm;
    StepName[I].AutoSize := False;
    StepName[I].Transparent := True;
    StepName[I].SetBounds(ScaleX(50), ScaleY(196) + (I - 1) * ScaleY(34), W - ScaleX(70), ScaleY(18));
    SetFont(StepName[I], 10, False, CLR_MUTE_TX);

    if I < 3 then
      StepLink[I] := NewPanel(WizardForm, ScaleX(35), ScaleY(212) + (I - 1) * ScaleY(34),
        ScaleX(2), ScaleY(18), CLR_BORDER);
  end;
  StepName[1].Caption := 'Boas-vindas';
  StepName[2].Caption := 'Instalação';
  StepName[3].Caption := 'Conclusão';
end;

// ============================================================
//  Etapas da barra lateral
// ============================================================
procedure SetStage(Active, Finished: Integer);
var
  I: Integer;
begin
  for I := 1 to 3 do begin
    if I <= Finished then begin
      StepDot[I].Caption := '●';
      StepDot[I].Font.Color := CLR_STEP_ON;
      SetFont(StepName[I], 10, False, CLR_STEP_ON);
    end
    else if I = Active then begin
      StepDot[I].Caption := '●';
      StepDot[I].Font.Color := CLR_VIOLET;
      SetFont(StepName[I], 10, True, CLR_TEXT);
    end
    else begin
      StepDot[I].Caption := '○';
      StepDot[I].Font.Color := CLR_MUTE;
      SetFont(StepName[I], 10, False, CLR_MUTE_TX);
    end;
  end;
  for I := 1 to 2 do
    if I <= Finished then
      StepLink[I].Color := CLR_STEP_ON
    else
      StepLink[I].Color := CLR_BORDER;
end;

// ============================================================
//  Botao principal roxo sobre o Next nativo
// ============================================================
procedure ForwardClick(Sender: TObject);
begin
  SendMessage(WizardForm.NextButton.Handle, BM_CLICK, 0, 0);
end;

procedure SyncPrimaryButton;
var
  B: TButton;
  C: String;
  L, T_, W_, H_: Integer;
begin
  B := WizardForm.NextButton;
  C := B.Caption;
  StringChangeEx(C, '&', '', True);
  C := Trim(C);

  L := B.Left;
  T_ := B.Top;
  W_ := B.Width;
  H_ := B.Height;

  if B.Visible and B.Enabled then begin
    PurpleBtn.SetBounds(L, T_, W_, H_);
    PurpleTxt.SetBounds(L, T_, W_, H_);
    PurpleTxt.Caption := C;
    PurpleBtn.Visible := True;
    PurpleTxt.Visible := True;
    PurpleBtn.BringToFront;
    PurpleTxt.BringToFront;
    B.Visible := False;
  end
  else begin
    PurpleBtn.Visible := False;
    PurpleTxt.Visible := False;
    B.Visible := True;
  end;
end;

// ============================================================
//  Paginas: fundo, tipografia e composicao
// ============================================================
procedure StylePages;
var
  I: Integer;
begin
  WizardForm.Color := CLR_BG;
  WizardForm.MainPanel.Color := CLR_BG;
  WizardForm.MainPanel.ParentBackground := False;

  for I := 0 to WizardForm.InnerNotebook.PageCount - 1 do begin
    TNewNotebookPage(WizardForm.InnerNotebook.Pages[I]).Color := CLR_BG;
    StyleControls(WizardForm.InnerNotebook.Pages[I]);
  end;

  TitleLabel := FindLabel(WizardForm, 'Title');
  SubTitleLabel := FindLabel(WizardForm, 'SubTitle');
  SetFont(TitleLabel, 17, True, CLR_TEXT);
  SetFont(SubTitleLabel, 9, False, CLR_DIM);

  // Barra de navegacao
  WizardForm.BackButton.Font.Name := 'Segoe UI';
  WizardForm.BackButton.Font.Size := 9;
  WizardForm.BackButton.Font.Color := CLR_DIM;
  WizardForm.CancelButton.Font.Name := 'Segoe UI';
  WizardForm.CancelButton.Font.Size := 9;
  WizardForm.CancelButton.Font.Color := CLR_DIM;
  WizardForm.NextButton.Font.Name := 'Segoe UI';
  WizardForm.NextButton.Font.Size := 9;
  WizardForm.NextButton.Font.Color := CLR_BG;
end;

procedure LayoutPages;
var
  Left_, W, H, FootTop: Integer;
  L: TLabel;
  Memo: TNewMemo;
begin
  Left_ := WizardForm.WizardBitmapImage.Width;
  W := WizardForm.ClientWidth - Left_;
  H := WizardForm.ClientHeight;
  FootTop := WizardForm.NextButton.Top - ScaleY(16);

  // A area das paginas ocupa tudo entre a barra lateral e o rodape.
  WizardForm.OuterNotebook.SetBounds(Left_, 0, W, FootTop);

  // Boas-vindas
  L := FindLabel(WizardForm.WelcomePage, 'WelcomeLabel1');
  if L <> nil then begin
    L.AutoSize := False;
    L.WordWrap := True;
    L.SetBounds(ScaleX(44), ScaleY(46), W - ScaleX(88), ScaleY(64));
    SetFont(L, 21, True, CLR_TEXT);
  end;
  L := FindLabel(WizardForm.WelcomePage, 'WelcomeLabel2');
  if L <> nil then begin
    L.Caption := '';
    L.Visible := False;
  end;

  // Pronto para instalar
  L := FindLabel(WizardForm.ReadyPage, 'ReadyLabel1');
  if L <> nil then begin
    L.AutoSize := False;
    L.WordWrap := True;
    L.SetBounds(ScaleX(44), ScaleY(34), W - ScaleX(88), ScaleY(40));
    SetFont(L, 20, True, CLR_TEXT);
  end;
  L := FindLabel(WizardForm.ReadyPage, 'ReadyLabel2');
  if L <> nil then begin
    L.AutoSize := False;
    L.WordWrap := True;
    L.SetBounds(ScaleX(44), ScaleY(86), W - ScaleX(96), ScaleY(44));
    SetFont(L, 9, False, CLR_DIM);
  end;
  Memo := TNewMemo(FindControl(WizardForm.ReadyPage, 'ReadyMemo'));
  if Memo <> nil then
    Memo.SetBounds(ScaleX(44), ScaleY(140), W - ScaleX(88), ScaleY(280));

  // Conclusao
  L := FindLabel(WizardForm.FinishedPage, 'FinishedHeadingLabel');
  if L <> nil then begin
    L.AutoSize := False;
    L.WordWrap := True;
    L.SetBounds(ScaleX(44), ScaleY(40), W - ScaleX(88), ScaleY(44));
    SetFont(L, 20, True, CLR_TEXT);
  end;
  L := FindLabel(WizardForm.FinishedPage, 'FinishedLabel');
  if L <> nil then begin
    L.AutoSize := False;
    L.WordWrap := True;
    L.SetBounds(ScaleX(44), ScaleY(98), W - ScaleX(96), ScaleY(150));
    SetFont(L, 9, False, CLR_DIM);
  end;
  L := FindLabel(WizardForm, 'RunListLabel');
  if L <> nil then begin
    L.AutoSize := False;
    L.SetBounds(ScaleX(44), ScaleY(244), W - ScaleX(96), ScaleY(20));
  end;
end;

procedure InitializeWizard;
begin
  if WizardSilent then Exit;
  AssetDir := ExpandConstant('{tmp}');
  ExtractTemporaryFile('logo-square.bmp');
  ExtractTemporaryFile('welcome.bmp');
  ExtractTemporaryFile('ready.bmp');
  ExtractTemporaryFile('btn-primary.bmp');

  WizardForm.Font.Name := 'Segoe UI';
  WizardForm.ClientWidth := ScaleX(900);
  WizardForm.ClientHeight := ScaleY(600);

  StylePages;
  BuildSidebar;

  PurpleBtn := TBitmapImage.Create(WizardForm);
  PurpleBtn.Parent := WizardForm;
  PurpleBtn.Stretch := True;
  PurpleBtn.BackColor := CLR_BG;
  PurpleBtn.Bitmap.LoadFromFile(AssetDir + '\btn-primary.bmp');
  PurpleBtn.Visible := False;
  PurpleBtn.OnClick := @ForwardClick;

  PurpleTxt := TLabel.Create(WizardForm);
  PurpleTxt.Parent := WizardForm;
  PurpleTxt.AutoSize := False;
  PurpleTxt.Transparent := True;
  PurpleTxt.Alignment := taCenter;
  PurpleTxt.Layout := tlCenter;
  PurpleTxt.Caption := '';
  SetFont(PurpleTxt, 9, True, CLR_TEXT);
  PurpleTxt.Visible := False;
  PurpleTxt.OnClick := @ForwardClick;


  LayoutPages;

  SetStage(1, 0);
  SyncPrimaryButton;

end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if WizardSilent then Exit;
  if CurPageID = wpWelcome then
    SetStage(1, 0)
  else if CurPageID = wpFinished then
    SetStage(3, 2)
  else
    SetStage(2, 1);
  SyncPrimaryButton;
end;

procedure CurShowWizardForm;
begin
  SyncPrimaryButton;
end;
[Messages]
WelcomeLabel1=Boas-vindas à instalação do [name]
WelcomeLabel2=O [name/ver] será instalado neste computador.
FinishedHeadingLabel=Concluindo a instalação do [name]
FinishedLabel=O [name] está instalado. Abra pelo menu Iniciar.
ClickFinish=Clique em Concluir para fechar a instalação.
ConfirmUninstall=Isto vai remover %1 e todos os seus arquivos deste computador.
UninstalledAll=%1 foi removido deste computador.
SetupAppRunningError=A instalação encontrou %1 em execução.%n%nFeche o programa e clique em OK para continuar, ou em Cancelar para sair.
UninstallAppRunningError=A desinstalação encontrou %1 em execução.%n%nFeche o programa e clique em OK para continuar, ou em Cancelar para sair.
ExitSetupTitle=Sair da instalação
ExitSetupMessage=A instalação não terminou. Se sair agora, o [name] não será instalado.%n%nVocê pode executar a instalação novamente mais tarde.%n%nSair da instalação?
ButtonNext=&Avançar
ButtonInstall=&Instalar
ButtonFinish=&Concluir
CreateDesktopIcon=Criar atalho na &área de trabalho
AdditionalIcons=Atalhos
