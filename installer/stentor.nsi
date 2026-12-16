; Stentor's installer: for the current user, no administrator rights, the same places as the Tauri
; installer used, so that it installs over 1.0.8 and earlier. Dressed in the program's skin: every page is
; a picture from art.py, with invisible buttons over the drawn ones.
; Build with installer\build.py, which draws the pictures first.

Unicode true
!ifndef VERSION
  !error "Pass the version: /DVERSION=x.y.z"
!endif

!define NAME "Stentor"
!define PUBLISHER "reteren"
!define EXE "stentor.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define APP_KEY "Software\${PUBLISHER}\${NAME}"
!define ROOT ".."
!define ART "build\art"
; Out of 1000; the track itself is already 10 dB down. Tests build with /DVOLUME=0.
!ifndef VOLUME
  !define VOLUME 300
!endif
!ifndef NOMUSIC
  !if /FileExists "music\music.mp3"
    !define MUSIC
  !endif
!endif

Name "${NAME}"
Caption "${NAME} Setup"
OutFile "${ROOT}\release\${NAME}_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${APP_KEY}" ""
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
Icon "${ROOT}\crates\stentor-gpui\assets\icons\icon.ico"
UninstallIcon "${ROOT}\crates\stentor-gpui\assets\icons\icon.ico"
AutoCloseWindow true
ShowInstDetails nevershow
ShowUninstDetails nevershow
BrandingText " "

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "${NAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "WinMessages.nsh"
!include "FileFunc.nsh"
!include "${ART}\layout.nsh"

; 1 at Windows scales below 150 %, 2 from there: the pictures stay sharp.
Var k
Var playing
Var volume
Var launch
Var background
Var backgroundImage
Var musicButton
Var musicImage
Var launchButton
Var launchImage
; 1 on the last page, where NSIS has switched Cancel off.
Var done

Page custom Welcome
Page instfiles "" Installing Installed
Page custom Finish FinishLeave
UninstPage uninstConfirm
UninstPage instfiles

!macro ART SCALE
  File "/oname=$PLUGINSDIR\welcome.bmp" "${ART}\welcome${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\install.bmp" "${ART}\install${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\finish.bmp" "${ART}\finish${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\launch-on.bmp" "${ART}\launch-on${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\launch-off.bmp" "${ART}\launch-off${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\music-on.bmp" "${ART}\music-on${SCALE}.bmp"
  File "/oname=$PLUGINSDIR\music-off.bmp" "${ART}\music-off${SCALE}.bmp"
!macroend

; A place from layout.nsh in screen pixels, into $1 $2 $3 $4.
!macro PLACE NAME
  IntOp $1 ${${NAME}_X} * $k
  IntOp $2 ${${NAME}_Y} * $k
  IntOp $3 ${${NAME}_W} * $k
  IntOp $4 ${${NAME}_H} * $k
!macroend

; An invisible button over a drawn one.
!macro HOTSPOT NAME FUNCTION
  !insertmacro PLACE ${NAME}
  ${NSD_CreateLabel} $1 $2 $3 $4 ""
  Pop $0
  SetCtlColors $0 "" transparent
  ${NSD_OnClick} $0 ${FUNCTION}
!macroend

Function .onInit
  InitPluginsDir
  StrCpy $launch 1
  ReadRegStr $playing HKCU "${APP_KEY}" "InstallerMusic"
  ${If} $playing == ""
    StrCpy $playing 1
  ${EndIf}
FunctionEnd

; Not called in a silent install: no window, no music.
Function .onGUIInit
  System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .r0'
  ${If} $0 >= 144
    StrCpy $k 2
    !insertmacro ART 2
  ${Else}
    StrCpy $k 1
    !insertmacro ART 1
  ${EndIf}

  ; No title bar or border of Windows: the frame is drawn.
  System::Call 'user32::SetWindowLongW(p $HWNDPARENT, i -16, p 0x82080000)'
  System::Call 'user32::SetWindowLongW(p $HWNDPARENT, i -20, p 0)'
  ; DWMWA_WINDOW_CORNER_PREFERENCE: do not round. DWMWA_BORDER_COLOR: none.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 33, *i 1, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 34, *i 0xFFFFFFFE, i 4)'
  !insertmacro PLACE WINDOW
  System::Call 'user32::GetSystemMetrics(i 0) i .r5'
  System::Call 'user32::GetSystemMetrics(i 1) i .r6'
  IntOp $5 $5 - $3
  IntOp $5 $5 / 2
  IntOp $6 $6 - $4
  IntOp $6 $6 / 2
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r5, i r6, i r3, i r4, i 0x24)'

  ; Only the page area stays, over the whole window.
  Call HideButtons
  ${ForEach} $0 1028 1039 + 1
    GetDlgItem $5 $HWNDPARENT $0
    ShowWindow $5 ${SW_HIDE}
  ${Next}
  GetDlgItem $5 $HWNDPARENT 1256
  ShowWindow $5 ${SW_HIDE}
  GetDlgItem $5 $HWNDPARENT 1018
  System::Call 'user32::MoveWindow(p r5, i 0, i 0, i r3, i r4, i 1)'

  ; The frame's corners are cut in twelve steps of one skin pixel.
  System::Call 'gdi32::CreateRectRgn(i 0, i 0, i r3, i r4) p .r6'
  IntOp $8 2 * $k
  ${ForEach} $0 0 11 + 1
    IntOp $1 12 - $0
    IntOp $1 $1 * $8
    IntOp $2 $0 * $8
    IntOp $7 $2 + $8
    IntOp $9 $3 - $1
    System::Call 'gdi32::CreateRectRgn(i 0, i r2, i r1, i r7) p .s'
    Call CutOut
    System::Call 'gdi32::CreateRectRgn(i r9, i r2, i r3, i r7) p .s'
    Call CutOut
    IntOp $2 $4 - $2
    IntOp $7 $4 - $7
    System::Call 'gdi32::CreateRectRgn(i 0, i r7, i r1, i r2) p .s'
    Call CutOut
    System::Call 'gdi32::CreateRectRgn(i r9, i r7, i r3, i r2) p .s'
    Call CutOut
  ${Next}
  System::Call 'user32::SetWindowRgn(p $HWNDPARENT, p r6, i 1)'

  ; A silent install never gets here; the check is for anyone who moves this code.
  !ifdef MUSIC
  ${IfNot} ${Silent}
    File "/oname=$PLUGINSDIR\music.mp3" "music\music.mp3"
    StrCpy $volume 0
    ; The path is quoted for MCI, so the command goes through a register: quotes inside a System
    ; call would end its string early.
    StrCpy $0 'open "$PLUGINSDIR\music.mp3" type mpegvideo alias stentor'
    System::Call 'winmm::mciSendStringW(w r0, p 0, i 0, p 0)'
    Call SetVolume
    System::Call 'winmm::mciSendStringW(w "play stentor repeat", p 0, i 0, p 0)'
  ${EndIf}
  !endif
FunctionEnd

; NSIS shows its Back, Next and Cancel again on every page.
Function HideButtons
  ${ForEach} $0 1 3 + 1
    GetDlgItem $5 $HWNDPARENT $0
    ShowWindow $5 ${SW_HIDE}
  ${Next}
FunctionEnd

; Takes the region on the stack out of the window's region in $6.
Function CutOut
  Exch $0
  System::Call 'gdi32::CombineRgn(p r6, p r6, p r0, i 4)'
  System::Call 'gdi32::DeleteObject(p r0)'
  Pop $0
FunctionEnd

Function SetVolume
  System::Call 'winmm::mciSendStringW(w "setaudio stentor volume to $volume", p 0, i 0, p 0)'
FunctionEnd

; The music comes in over a second and a half.
Function FadeIn
  IntOp $volume $volume + 10
  ${If} $volume >= ${VOLUME}
    StrCpy $volume ${VOLUME}
    ${NSD_KillTimer} FadeIn
  ${EndIf}
  Call SetVolume
FunctionEnd

; The music goes out over a second, after the window is gone.
Function .onGUIEnd
  !ifdef MUSIC
    ${If} $playing == 1
      ${DoWhile} $volume > 0
        IntOp $volume $volume - 10
        ${If} $volume < 0
          StrCpy $volume 0
        ${EndIf}
        Call SetVolume
        Sleep 33
      ${Loop}
    ${EndIf}
    System::Call 'winmm::mciSendStringW(w "close stentor", p 0, i 0, p 0)'
  !endif
FunctionEnd

Function ToggleMusic
  Pop $0
  ${If} $playing == 1
    StrCpy $playing 0
    StrCpy $volume 0
    ${NSD_KillTimer} FadeIn
  ${Else}
    StrCpy $playing 1
    StrCpy $volume ${VOLUME}
  ${EndIf}
  Call SetVolume
  WriteRegStr HKCU "${APP_KEY}" "InstallerMusic" $playing
  Call ShowMusic
FunctionEnd

Function ShowMusic
  ${NSD_FreeImage} $musicImage
  ${If} $playing == 1
    ${NSD_SetBitmap} $musicButton "$PLUGINSDIR\music-on.bmp" $musicImage
  ${Else}
    ${NSD_SetBitmap} $musicButton "$PLUGINSDIR\music-off.bmp" $musicImage
  ${EndIf}
FunctionEnd

; Pressed anywhere on the picture, the window follows the hand.
Function Drag
  Pop $0
  System::Call 'user32::GetMessagePos() i .r0'
  System::Call 'user32::ReleaseCapture()'
  SendMessage $HWNDPARENT ${WM_NCLBUTTONDOWN} 2 $0
FunctionEnd

; The window stops painting until the next page has its picture: Windows would paint the bare page
; grey and white between them.
Function Next
  Pop $0
  LockWindow on
  SendMessage $HWNDPARENT 0x408 1 0
FunctionEnd

; Posted: NSIS ignores a Cancel sent while it is still inside the click's callback. On the last page
; Cancel is off, and the cross finishes, as FINISH does.
Function Close
  Pop $0
  ${If} $done == 1
    System::Call 'user32::PostMessageW(p $HWNDPARENT, i 0x408, p 1, p 0)'
  ${Else}
    System::Call 'user32::PostMessageW(p $HWNDPARENT, i ${WM_COMMAND}, p 2, p 0)'
  ${EndIf}
FunctionEnd

; The page's picture under everything, and the music and close buttons.
!macro PAGE PICTURE
  Call HideButtons
  nsDialogs::Create 1018
  Pop $0
  SetCtlColors $0 "" 0x140606
  !ifdef MUSIC
    !insertmacro PLACE MUSIC
    ${NSD_CreateBitmap} $1 $2 $3 $4 ""
    Pop $musicButton
    StrCpy $musicImage 0
    Call ShowMusic
    ${NSD_OnClick} $musicButton ToggleMusic
  !endif
  !insertmacro HOTSPOT CLOSE Close
  ${NSD_CreateBitmap} 0 0 100% 100% ""
  Pop $background
  ${NSD_SetBitmap} $background "$PLUGINSDIR\${PICTURE}.bmp" $backgroundImage
  ${NSD_OnClick} $background Drag
!macroend

; A new child window goes under the ones before it: the picture goes back under the page's buttons.
!macro BACK
  System::Call 'user32::SetWindowPos(p $background, p 1, i 0, i 0, i 0, i 0, i 0x13)'
  LockWindow off
!macroend

Function Welcome
  !insertmacro PAGE welcome
  !insertmacro HOTSPOT INSTALL Next
  !insertmacro BACK
  !ifdef MUSIC
    ${If} $playing == 1
      ${NSD_CreateTimer} FadeIn 50
    ${EndIf}
  !endif
  nsDialogs::Show
  ${NSD_FreeImage} $backgroundImage
FunctionEnd

; NSIS's own page: its list and texts go, its progress bar turns into a red bar in an LCD bezel.
Function Installing
  !ifdef MUSIC
    ${If} $playing == 1
      StrCpy $volume ${VOLUME}
      Call SetVolume
    ${EndIf}
  !endif
  Call HideButtons
  FindWindow $5 "#32770" "" $HWNDPARENT
  SetCtlColors $5 "" 0x140606
  !insertmacro PLACE WINDOW
  System::Call 'user32::MoveWindow(p r5, i 0, i 0, i r3, i r4, i 1)'
  ${ForEach} $0 1006 1027 + 1
    GetDlgItem $6 $5 $0
    ShowWindow $6 ${SW_HIDE}
  ${Next}
  !insertmacro PLACE WINDOW
  ; 0x5000000E: WS_CHILD, WS_VISIBLE, SS_BITMAP.
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x5000000E, i 0, i 0, i r3, i r4, p r5, p 0, p 0, p 0) p .r6'
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\install.bmp", i 0, i 0, i 0, i 0x10) p .r7'
  SendMessage $6 0x172 0 $7
  System::Call 'user32::SetWindowPos(p r6, p 1, i 0, i 0, i 0, i 0, i 0x13)'
  GetDlgItem $6 $5 1004
  System::Call 'uxtheme::SetWindowTheme(p r6, w "", w "")'
  System::Call 'user32::SetWindowLongW(p r6, i -16, p 0x50000001)'
  System::Call 'user32::SetWindowLongW(p r6, i -20, p 0)'
  SendMessage $6 0x409 0 0x003030FF
  SendMessage $6 0x2001 0 0x00060612
  !insertmacro PLACE BAR
  IntOp $0 8 * $k
  IntOp $1 $1 + $0
  IntOp $0 6 * $k
  IntOp $2 $2 + $0
  IntOp $0 16 * $k
  IntOp $3 $3 - $0
  IntOp $0 12 * $k
  IntOp $4 $4 - $0
  System::Call 'user32::SetWindowPos(p r6, p 0, i r1, i r2, i r3, i r4, i 0x24)'
  LockWindow off
FunctionEnd

Function Installed
  LockWindow on
FunctionEnd

Function ShowLaunch
  ${NSD_FreeImage} $launchImage
  ${If} $launch == 1
    ${NSD_SetBitmap} $launchButton "$PLUGINSDIR\launch-on.bmp" $launchImage
  ${Else}
    ${NSD_SetBitmap} $launchButton "$PLUGINSDIR\launch-off.bmp" $launchImage
  ${EndIf}
FunctionEnd

Function ToggleLaunch
  Pop $0
  ${If} $launch == 1
    StrCpy $launch 0
  ${Else}
    StrCpy $launch 1
  ${EndIf}
  Call ShowLaunch
FunctionEnd

Function Finish
  StrCpy $done 1
  !insertmacro PAGE finish
  !insertmacro PLACE LAUNCH
  ${NSD_CreateBitmap} $1 $2 $3 $4 ""
  Pop $launchButton
  StrCpy $launchImage 0
  Call ShowLaunch
  ${NSD_OnClick} $launchButton ToggleLaunch
  !insertmacro HOTSPOT FINISH Next
  !insertmacro BACK
  nsDialogs::Show
  ${NSD_FreeImage} $backgroundImage
FunctionEnd

Function FinishLeave
  ${If} $launch == 1
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

; Stentor ends itself before the installer touches its files: the installer would kill the guards
; together with the mixer, and programs that Stentor boosted or ducked would stay quiet (D-026).
Section "Install"
  SetOutPath "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ExecWait '"$INSTDIR\${EXE}" --close'
  ${EndIf}
  File "${ROOT}\target\release\${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortCut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKCU "${APP_KEY}" "" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "MainBinaryName" "${EXE}"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; Stentor's own update runs this silently with /RELAUNCH: the new Stentor starts in the tray (D-048).
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${EXE}" --autostart'
  ${EndIf}
SectionEnd

; The settings stay, as they did with the Tauri installer.
Section "Uninstall"
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ExecWait '"$INSTDIR\${EXE}" --uninstall'
  ${EndIf}
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
SectionEnd
