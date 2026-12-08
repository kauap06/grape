; Grape - Custom Dark Installer (Inno Setup)
; Compile with: ISCC.exe installer_grape.iss

#define AppName "Grape"
#define AppVersion "3.0.0"
#define AppPublisher "Grape"
#define AppExeName "grape.exe"
#define SourceDir "C:\Users\kaua\Documents\grape-rust\dist\grape-portable"
#define OutputDir "C:\Users\kaua\Documents\grape-rust\dist"
#define OutputBaseFilename "grape-setup-3.0.0"
#define SetupIconFile "C:\Users\kaua\Documents\grape-rust\dist\grape-portable\icon.ico"
#define AssetsDir "C:\Users\kaua\Documents\grape-rust\installer-assets"

[Setup]
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={localappdata}\{#AppName}
DefaultGroupName={#AppName}
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile={#SetupIconFile}
Compression=lzma/ultra64
SolidCompression=yes
WizardStyle=modern
DisableWelcomePage=no
PrivilegesRequired=lowest
DisableDirPage=no
DisableProgramGroupPage=no
UninstallDisplayIcon={app}\{#AppExeName}
CreateAppDir=yes
AppCopyright=© 2024 Grape. Todos os direitos reservados.
AppComments=Chamadas de voz e vídeo com compartilhamento de tela

[Languages]
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#AssetsDir}\sidebar.bmp"; Flags: dontcopy
Source: "{#AssetsDir}\logo.bmp"; Flags: dontcopy

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\icon.ico"
Name: "{commondesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon; IconFilename: "{app}\icon.ico"

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
// ============================================================
//  Grape dark theme
// ============================================================
const
  GrapeBg        = $120C0D;   // #0D0C12 - charcoal
  GrapePurple    = $E82F79;   // #792FE8 - deep purple (primary)
  GrapePurpleSoft= $FF3F96;   // #963FFF - lighter purple (hover/done)
  GrapeWhite     = $FFFFFF;   // primary text
  GrapeTextDim   = $B4A4A9;   // #A9A4B4 - secondary text
  GrapeTextMute  = $80666E;   // #6E6680 - inactive/step text
  GrapeBorder    = $2C2024;   // #24202C - subtle border
  BM_CLICK       = $00F5;

var
  AssetDir: String;
  StepBullet: array[1..3] of TLabel;
  StepNameLbl: array[1..3] of TLabel;
  NextOverlay: TPanel;
  NextOverlayLabel: TLabel;

procedure StyleLabel(L: TLabel; AColor: TColor; ASize: Integer; ABold: Boolean);
begin
  L.Font.Name := 'Segoe UI';
  L.Font.Size := ASize;
  L.Font.Color := AColor;
  if ABold then
    L.Font.Style := [fsBold]
  else
    L.Font.Style := [];
end;

procedure StyleStatic(T: TNewStaticText; AColor: TColor; ASize: Integer; ABold: Boolean);
begin
  T.Font.Name := 'Segoe UI';
  T.Font.Size := ASize;
  T.Font.Color := AColor;
  T.Color := GrapeBg;
  if ABold then
    T.Font.Style := [fsBold]
  else
    T.Font.Style := [];
end;

// ============================================================
//  Primary button (purple) overlaid on the native Next button.
//  Clicks are forwarded with BM_CLICK; the native behavior
//  (page navigation, install, finish) stays 100% intact.
// ============================================================
procedure NextOverlayClick(Sender: TObject);
begin
  SendMessage(WizardForm.NextButton.Handle, BM_CLICK, 0, 0);
end;

procedure SyncNextOverlay;
var
  Cap: String;
begin
  if NextOverlay = nil then
    Exit;
  NextOverlay.Visible := WizardForm.NextButton.Visible and WizardForm.NextButton.Enabled;
  if not NextOverlay.Visible then
    Exit;
  NextOverlay.SetBounds(WizardForm.NextButton.Left, WizardForm.NextButton.Top,
    WizardForm.NextButton.Width, WizardForm.NextButton.Height);
  Cap := WizardForm.NextButton.Caption;
  StringChange(Cap, '&', '');
  NextOverlayLabel.Caption := Cap;
end;

// ============================================================
//  Sidebar progress: Boas-vindas -> Instalação -> Conclusão
// ============================================================
procedure SetStage(ActiveStep, DoneCount: Integer);
var
  I: Integer;
begin
  for I := 1 to 3 do begin
    if I <= DoneCount then begin
      StepBullet[I].Caption := '●';
      StepBullet[I].Font.Color := GrapePurpleSoft;
      StepNameLbl[I].Font.Color := GrapePurpleSoft;
      StepNameLbl[I].Font.Style := [];
    end else
      if I = ActiveStep then begin
        StepBullet[I].Caption := '●';
        StepBullet[I].Font.Color := GrapePurple;
        StepNameLbl[I].Font.Color := GrapeWhite;
        StepNameLbl[I].Font.Style := [fsBold];
      end else begin
        StepBullet[I].Caption := '○';
        StepBullet[I].Font.Color := GrapeTextMute;
        StepNameLbl[I].Font.Color := GrapeTextMute;
        StepNameLbl[I].Font.Style := [];
      end;
  end;
end;

procedure InitializeWizard();
var
  SidebarW, I, SepTop: Integer;
  Sidebar: TPanel;
  SidebarDeco: TBitmapImage;
  LogoImg: TBitmapImage;
  BrandLabel, TagLabel, VerLabel: TLabel;
  Sep: TPanel;
begin
  AssetDir := ExpandConstant('{tmp}');
  ExtractTemporaryFile('sidebar.bmp');
  ExtractTemporaryFile('logo.bmp');

  WizardForm.Font.Name := 'Segoe UI';
  WizardForm.ClientWidth := ScaleX(860);
  WizardForm.ClientHeight := ScaleY(545);
  WizardForm.Color := GrapeBg;

  SidebarW := ScaleX(230);

  // ---------------- Sidebar ----------------
  Sidebar := TPanel.Create(WizardForm);
  Sidebar.Parent := WizardForm;
  Sidebar.Left := 0;
  Sidebar.Top := 0;
  Sidebar.Width := SidebarW;
  Sidebar.Height := WizardForm.ClientHeight;
  Sidebar.Color := GrapeBg;
  Sidebar.BevelOuter := bvNone;
  Sidebar.ParentBackground := False;
  Sidebar.TabStop := False;

  // decorative purple glows (baked bitmap, bottom of the sidebar)
  SidebarDeco := TBitmapImage.Create(WizardForm);
  SidebarDeco.Bitmap.LoadFromFile(AssetDir + '\sidebar.bmp');
  SidebarDeco.Stretch := True;
  SidebarDeco.Parent := Sidebar;
  SidebarDeco.Left := 0;
  SidebarDeco.Width := SidebarW;
  SidebarDeco.Height := ScaleY(272);
  SidebarDeco.Top := Sidebar.Height - SidebarDeco.Height;

  // Grape logo
  LogoImg := TBitmapImage.Create(WizardForm);
  LogoImg.Bitmap.LoadFromFile(AssetDir + '\logo.bmp');
  LogoImg.Stretch := True;
  LogoImg.Parent := Sidebar;
  LogoImg.Left := ScaleX(24);
  LogoImg.Top := ScaleY(24);
  LogoImg.Width := ScaleX(56);
  LogoImg.Height := ScaleY(56);

  BrandLabel := TLabel.Create(WizardForm);
  BrandLabel.Parent := Sidebar;
  BrandLabel.Left := ScaleX(24);
  BrandLabel.Top := ScaleY(90);
  BrandLabel.Caption := 'grape';
  BrandLabel.Color := GrapeBg;
  BrandLabel.Transparent := False;
  StyleLabel(BrandLabel, GrapeWhite, 21, True);

  TagLabel := TLabel.Create(WizardForm);
  TagLabel.Parent := Sidebar;
  TagLabel.Left := ScaleX(24);
  TagLabel.Top := ScaleY(130);
  TagLabel.Width := SidebarW - ScaleX(48);
  TagLabel.Height := ScaleY(42);
  TagLabel.AutoSize := False;
  TagLabel.WordWrap := True;
  TagLabel.Caption := 'Conecte-se, jogue com as pessoas que você gosta.';
  TagLabel.Color := GrapeBg;
  TagLabel.Transparent := False;
  StyleLabel(TagLabel, GrapeTextDim, 9, False);

  VerLabel := TLabel.Create(WizardForm);
  VerLabel.Parent := Sidebar;
  VerLabel.Left := ScaleX(24);
  VerLabel.Top := ScaleY(180);
  VerLabel.Caption := 'versão 3.0.0';
  VerLabel.Color := GrapeBg;
  VerLabel.Transparent := False;
  StyleLabel(VerLabel, GrapeTextMute, 8, False);

  // vertical progress indicator
  for I := 1 to 3 do begin
    StepBullet[I] := TLabel.Create(WizardForm);
    StepBullet[I].Parent := Sidebar;
    StepBullet[I].Left := ScaleX(26);
    StepBullet[I].Top := ScaleY(282) + (I - 1) * ScaleY(40);
    StepBullet[I].Caption := '○';
    StepBullet[I].Color := GrapeBg;
    StepBullet[I].Transparent := False;
    StyleLabel(StepBullet[I], GrapeTextMute, 10, False);

    StepNameLbl[I] := TLabel.Create(WizardForm);
    StepNameLbl[I].Parent := Sidebar;
    StepNameLbl[I].Left := ScaleX(52);
    StepNameLbl[I].Top := ScaleY(283) + (I - 1) * ScaleY(40);
    StepNameLbl[I].Caption := '';
    StepNameLbl[I].Color := GrapeBg;
    StepNameLbl[I].Transparent := False;
    StyleLabel(StepNameLbl[I], GrapeTextMute, 10, False);
  end;
  StepNameLbl[1].Caption := 'Boas-vindas';
  StepNameLbl[2].Caption := 'Instalação';
  StepNameLbl[3].Caption := 'Conclusão';

  // ---------------- Main content area ----------------
  WizardForm.Bevel.Visible := False;
  WizardForm.Bevel1.Visible := False;
  WizardForm.OuterNotebook.Align := alNone;
  SepTop := WizardForm.NextButton.Top - ScaleY(12);
  WizardForm.OuterNotebook.SetBounds(SidebarW, 0,
    WizardForm.ClientWidth - SidebarW, SepTop);

  Sep := TPanel.Create(WizardForm);
  Sep.Parent := WizardForm;
  Sep.BevelOuter := bvNone;
  Sep.ParentBackground := False;
  Sep.Color := GrapeBorder;
  Sep.TabStop := False;
  Sep.SetBounds(SidebarW, SepTop, WizardForm.ClientWidth - SidebarW, ScaleY(1));

  WizardForm.CancelButton.Left := SidebarW + ScaleX(10);

  // page surfaces
  WizardForm.WelcomePage.Color := GrapeBg;
  WizardForm.InnerPage.Color := GrapeBg;
  WizardForm.FinishedPage.Color := GrapeBg;
  for I := 0 to WizardForm.InnerNotebook.PageCount - 1 do
    WizardForm.InnerNotebook.Pages[I].Color := GrapeBg;
  WizardForm.MainPanel.Color := GrapeBg;
  WizardForm.MainPanel.ParentBackground := False;

  // Remove as ilustrações genéricas do Inno Setup.
  WizardForm.WizardBitmapImage.Visible := False;
  WizardForm.WizardBitmapImage2.Visible := False;
  WizardForm.WizardSmallBitmapImage.Visible := False;
  WizardForm.SelectDirBitmapImage.Visible := False;
  WizardForm.SelectGroupBitmapImage.Visible := False;
  WizardForm.PreparingErrorBitmapImage.Visible := False;

  // A página de boas-vindas passa a usar toda a área de conteúdo.
  WizardForm.WelcomeLabel1.AutoSize := False;
  WizardForm.WelcomeLabel1.SetBounds(ScaleX(40), ScaleY(64),
    WizardForm.ClientWidth - SidebarW - ScaleX(80), ScaleY(38));
  WizardForm.WelcomeLabel2.AutoSize := False;
  WizardForm.WelcomeLabel2.WordWrap := True;
  WizardForm.WelcomeLabel2.SetBounds(ScaleX(40), ScaleY(112),
    WizardForm.ClientWidth - SidebarW - ScaleX(80), ScaleY(150));

  // page typography
  StyleStatic(WizardForm.PageNameLabel, GrapeWhite, 16, True);
  StyleStatic(WizardForm.PageDescriptionLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.WelcomeLabel1, GrapeWhite, 18, True);
  StyleStatic(WizardForm.WelcomeLabel2, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.SelectDirLabel, GrapeWhite, 11, True);
  StyleStatic(WizardForm.SelectDirBrowseLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.SelectComponentsLabel, GrapeWhite, 11, True);
  StyleStatic(WizardForm.ComponentsDiskSpaceLabel, GrapeTextDim, 9, False);
  StyleStatic(WizardForm.SelectStartMenuFolderLabel, GrapeWhite, 11, True);
  StyleStatic(WizardForm.SelectStartMenuFolderBrowseLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.SelectTasksLabel, GrapeWhite, 11, True);
  StyleStatic(WizardForm.ReadyLabel, GrapeWhite, 11, True);
  StyleStatic(WizardForm.LicenseLabel1, GrapeTextDim, 10, False);
  WizardForm.LicenseAcceptedRadio.Font.Color := GrapeTextDim;
  WizardForm.LicenseNotAcceptedRadio.Font.Color := GrapeTextDim;
  StyleStatic(WizardForm.UserInfoNameLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.UserInfoOrgLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.UserInfoSerialLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.StatusLabel, GrapeTextDim, 9, False);
  StyleStatic(WizardForm.FilenameLabel, GrapeTextDim, 9, False);
  StyleStatic(WizardForm.PreparingLabel, GrapeTextDim, 10, False);
  StyleStatic(WizardForm.FinishedHeadingLabel, GrapeWhite, 18, True);
  StyleStatic(WizardForm.FinishedLabel, GrapeTextDim, 10, False);

  WizardForm.NoIconsCheck.Font.Color := GrapeTextDim;
  WizardForm.YesRadio.Font.Color := GrapeTextDim;
  WizardForm.NoRadio.Font.Color := GrapeTextDim;
  WizardForm.PreparingYesRadio.Font.Color := GrapeTextDim;
  WizardForm.PreparingNoRadio.Font.Color := GrapeTextDim;
  WizardForm.CancelButton.Font.Name := 'Segoe UI';

  // ---------------- Primary purple button ----------------
  NextOverlay := TPanel.Create(WizardForm);
  NextOverlay.Parent := WizardForm;
  NextOverlay.BevelOuter := bvNone;
  NextOverlay.ParentBackground := False;
  NextOverlay.Color := GrapePurple;
  NextOverlay.TabStop := False;
  NextOverlay.OnClick := @NextOverlayClick;

  NextOverlayLabel := TLabel.Create(WizardForm);
  NextOverlayLabel.Parent := NextOverlay;
  NextOverlayLabel.AutoSize := False;
  NextOverlayLabel.Align := alClient;
  NextOverlayLabel.Alignment := taCenter;
  NextOverlayLabel.Layout := tlCenter;
  NextOverlayLabel.Transparent := True;
  NextOverlayLabel.Font.Name := 'Segoe UI';
  NextOverlayLabel.Font.Size := 9;
  NextOverlayLabel.Font.Style := [fsBold];
  NextOverlayLabel.Font.Color := GrapeWhite;
  NextOverlayLabel.OnClick := @NextOverlayClick;

  SetStage(1, 0);
  SyncNextOverlay;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpWelcome then
    SetStage(1, 0)
  else if CurPageID = wpFinished then
    SetStage(3, 2)
  else
    SetStage(2, 1);
  SyncNextOverlay;
end;
