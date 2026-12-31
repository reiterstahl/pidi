; Instalador de Pidi, hermano del de Zas. Se instala por usuario, sin permisos de administrador.
; Lo compila tools/compilar.sh: makensis -DVERSION=x.y.z instalador/pidi.nsi
;
; Silencioso: Instalar-Pidi.exe /S. Con /FIRMA suma el complemento que firma y con /SINFIRMA lo quita; sin ninguna de
; las dos, queda como estaba.

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WinVer.nsh"
!include "x64.nsh"

Name "Pidi"
OutFile "..\dist\Instalar-Pidi-${VERSION}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Pidi"
InstallDirRegKey HKCU "Software\Pidi" "Carpeta"
; Tal como son, para que un antivirus vea los programas sin tener que sacarlos.
SetCompress off
ManifestDPIAware true
BrandingText "Pidi ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Pidi"
VIAddVersionKey "FileDescription" "Instalador de Pidi"
VIAddVersionKey "OriginalFilename" "Instalar-Pidi-${VERSION}.exe"
VIAddVersionKey "CompanyName" "Reiterstahl"
VIAddVersionKey "LegalCopyright" "Copyright © 2026 Rolando QR. Licencia GNU GPL 3.0."
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

; El desinstalador nace al armar el instalador. Para firmarlo, tools/armar.sh lo saca una vez y después lo devuelve firmado.
!ifdef SACAR_DESINSTALADOR
  !uninstfinalize 'cp "%1" "${SACAR_DESINSTALADOR}"' = 0
!endif
!ifdef DESINSTALADOR
  !uninstfinalize 'cp "${DESINSTALADOR}" "%1"' = 0
!endif

!define ORIGEN "..\dist\Pidi-${VERSION}"
!define CLASES "Software\Classes"
!define DESINSTALAR "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pidi"
!define RUTAS "Software\Microsoft\Windows\CurrentVersion\App Paths\pidi.exe"

; --- Páginas -------------------------------------------------------------------------------------

!define MUI_ICON "..\arte\pidi.ico"
!define MUI_UNICON "..\arte\pidi.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\arte\instalador.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "$(TITULO)"
!define MUI_WELCOMEPAGE_TEXT "$(BIENVENIDA)"

!define MUI_FINISHPAGE_TITLE "$(LISTO)"
!define MUI_FINISHPAGE_TEXT "$(FINAL)"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_FINISHPAGE_RUN_TEXT "$(ELEGIR)"
!define MUI_FINISHPAGE_RUN_FUNCTION ElegirPredeterminado
!define MUI_FINISHPAGE_NOREBOOTSUPPORT

; Firmar es optativo: una casilla en la primera página, sin marcar, salvo que ya esté instalado.
Var ConFirma
Var Casilla
!define MUI_PAGE_CUSTOMFUNCTION_SHOW OfrecerFirma
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE AnotarFirma
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; El de Windows. Con uno que no sea ninguno de los dos, el primero de la lista.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "SpanishInternational"

!macro FRASE NOMBRE INGLES ESPANOL
  LangString ${NOMBRE} ${LANG_ENGLISH} "${INGLES}"
  LangString ${NOMBRE} ${LANG_SPANISH} "${ESPANOL}"
  LangString ${NOMBRE} ${LANG_SPANISHINTERNATIONAL} "${ESPANOL}"
!macroend
!define FRASE "!insertmacro FRASE"

${FRASE} TITULO "Install Pidi" "Instalar Pidi"
${FRASE} BIENVENIDA "A simple and very fast PDF reader.$\r$\n$\r$\nIt installs for your user only, without administrator permissions. Your usual reader remains the default until you change it." \
  "Un lector de PDF simple y muy rápido.$\r$\n$\r$\nSe instala solo para tu usuario, sin permisos de administrador. Tu lector de siempre sigue siendo el predeterminado hasta que vos lo cambies."
${FRASE} FIRMAR "Also install document signing" "Instalar también la firma de documentos"
${FRASE} FIRMAR_QUE "Optional. For Costa Rica's digital signature, with your card or your phone (GAUDI)." \
  "Opcional. Para la firma digital de Costa Rica, con tarjeta o con el teléfono (GAUDI)."
${FRASE} LISTO "Pidi is ready" "Pidi está listo"
${FRASE} FINAL "To try it: right-click a PDF, Open with, Pidi.$\r$\n$\r$\nIf you want all your PDFs to open with Pidi, check the box. Windows Settings will open so you can confirm it." \
  "Para probarlo: clic derecho en un PDF, Abrir con, Pidi.$\r$\n$\r$\nSi querés que todos tus PDF se abran con Pidi, marcá la casilla. Se abre la Configuración de Windows para que lo confirmes."
${FRASE} ELEGIR "Choose Pidi as the default reader" "Elegir Pidi como lector predeterminado"
${FRASE} ABIERTO "Pidi is open and will be closed to continue." "Pidi está abierto y se va a cerrar para continuar."
${FRASE} SIGUE_ABIERTO "Pidi is still open. Close it and try again." "Pidi sigue abierto. Cerralo y probá de nuevo."
${FRASE} NECESITA "Pidi needs 64-bit Windows 10 or later." "Pidi necesita Windows 10 o posterior, de 64 bits."
${FRASE} DOCUMENTO "PDF document" "Documento PDF"
${FRASE} DESCRIPCION "A simple and very fast PDF reader." "Lector de PDF simple y muy rápido."

; --- Ayudas --------------------------------------------------------------------------------------

!define SHCNE_ASSOCCHANGED 0x08000000
!macro AVISAR_AL_EXPLORADOR
  System::Call 'shell32::SHChangeNotify(i ${SHCNE_ASSOCCHANGED}, i 0, p 0, p 0)'
!macroend

!define /ifndef SYNCHRONIZE 0x00100000
; Pidi no guarda nada pendiente: cerrarlo no pierde trabajo. Cada documento es una ventana aparte.
!macro CERRAR_PIDI
  FindWindow $0 "Pidi"
  ${If} $0 P<> 0
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "$(ABIERTO)" /SD IDOK IDOK +2
    Abort
    ${For} $1 1 40
      FindWindow $0 "Pidi"
      ${If} $0 P= 0
        ${Break}
      ${EndIf}
      ; Se espera al proceso y no a la ventana: mientras viva, pidi.exe no se puede reemplazar.
      System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r2)'
      System::Call 'kernel32::OpenProcess(i ${SYNCHRONIZE}, i 0, i r2) p .r3'
      System::Call 'user32::PostMessage(p r0, i ${WM_CLOSE}, p 0, p 0)'
      System::Call 'kernel32::WaitForSingleObject(p r3, i 1500)'
      System::Call 'kernel32::CloseHandle(p r3)'
      Sleep 50
    ${Next}
    ${If} $0 P<> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "$(SIGUE_ABIERTO)" /SD IDOK
      Abort
    ${EndIf}
  ${EndIf}
!macroend

; El complemento termina solo al cerrarse Pidi, pero si justo está firmando, primero acaba.
!macro ESPERAR_AL_QUE_FIRMA
  ${If} ${FileExists} "$INSTDIR\firma\pidi-firma.exe"
    ${For} $1 1 150
      ClearErrors
      FileOpen $0 "$INSTDIR\firma\pidi-firma.exe" a
      ${IfNot} ${Errors}
        FileClose $0
        ${Break}
      ${EndIf}
      Sleep 100
    ${Next}
    ${If} $1 > 150
      MessageBox MB_OK|MB_ICONEXCLAMATION "$(SIGUE_ABIERTO)" /SD IDOK
      Abort
    ${EndIf}
  ${EndIf}
!macroend

; Con lo que recuerda: la identificación de quien firma, su firma manuscrita y las copias que esperaban al teléfono. Esas
; carpetas son solo de Pidi.
!macro QUITAR_FIRMA
  ${If} ${FileExists} "$INSTDIR\firma\pidi-firma.exe"
    Delete "$INSTDIR\firma\pidi-firma.exe"
    Delete "$INSTDIR\firma\LICENCIAS.txt"
    RMDir "$INSTDIR\firma"
    DeleteRegKey HKCU "Software\Pidi\Firma"
    RMDir /r "$LOCALAPPDATA\Pidi\GAUDI"
    RMDir /r "$LOCALAPPDATA\Pidi\Firma"
    RMDir "$LOCALAPPDATA\Pidi"
  ${EndIf}
!macroend

; --- Instalar ------------------------------------------------------------------------------------

Section "Pidi"
  !insertmacro CERRAR_PIDI
  !insertmacro ESPERAR_AL_QUE_FIRMA
  ${If} $ConFirma = 1
    SetOutPath "$INSTDIR\firma"
    File "..\dist\firma\pidi-firma.exe"
    File "..\dist\firma\LICENCIAS.txt"
  ${Else}
    !insertmacro QUITAR_FIRMA
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "${ORIGEN}\pidi.exe"
  File "${ORIGEN}\pdfium.dll"
  File "..\dist\LICENCIAS.txt"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\Pidi.lnk" "$INSTDIR\pidi.exe"

  WriteRegStr HKCU "${CLASES}\Pidi.PDF" "" "$(DOCUMENTO)"
  WriteRegStr HKCU "${CLASES}\Pidi.PDF\DefaultIcon" "" "$INSTDIR\pidi.exe,0"
  WriteRegStr HKCU "${CLASES}\Pidi.PDF\shell\open\command" "" '"$INSTDIR\pidi.exe" "%1"'
  WriteRegStr HKCU "${CLASES}\.pdf\OpenWithProgids" "Pidi.PDF" ""
  WriteRegStr HKCU "${CLASES}\Applications\pidi.exe" "FriendlyAppName" "Pidi"
  WriteRegStr HKCU "${CLASES}\Applications\pidi.exe\SupportedTypes" ".pdf" ""
  WriteRegStr HKCU "${CLASES}\Applications\pidi.exe\shell\open\command" "" '"$INSTDIR\pidi.exe" "%1"'
  WriteRegStr HKCU "Software\Pidi" "Carpeta" "$INSTDIR"
  WriteRegStr HKCU "Software\Pidi\Capabilities" "ApplicationName" "Pidi"
  WriteRegStr HKCU "Software\Pidi\Capabilities" "ApplicationDescription" "$(DESCRIPCION)"
  WriteRegStr HKCU "Software\Pidi\Capabilities" "ApplicationIcon" "$INSTDIR\pidi.exe,0"
  WriteRegStr HKCU "Software\Pidi\Capabilities\FileAssociations" ".pdf" "Pidi.PDF"
  WriteRegStr HKCU "Software\RegisteredApplications" "Pidi" "Software\Pidi\Capabilities"
  WriteRegStr HKCU "${RUTAS}" "" "$INSTDIR\pidi.exe"

  WriteRegStr HKCU "${DESINSTALAR}" "DisplayName" "Pidi"
  WriteRegStr HKCU "${DESINSTALAR}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${DESINSTALAR}" "DisplayIcon" "$INSTDIR\pidi.exe,0"
  WriteRegStr HKCU "${DESINSTALAR}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${DESINSTALAR}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegStr HKCU "${DESINSTALAR}" "QuietUninstallString" '"$INSTDIR\Desinstalar.exe" /S'
  WriteRegDWORD HKCU "${DESINSTALAR}" "NoModify" 1
  WriteRegDWORD HKCU "${DESINSTALAR}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${DESINSTALAR}" "EstimatedSize" $0
  !insertmacro AVISAR_AL_EXPLORADOR
SectionEnd

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(NECESITA)" /SD IDOK
    Abort
  ${EndIf}
  StrCpy $ConFirma 0
  ${If} ${FileExists} "$INSTDIR\firma\pidi-firma.exe"
    StrCpy $ConFirma 1
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/FIRMA" $1
  ${IfNot} ${Errors}
    StrCpy $ConFirma 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/SINFIRMA" $1
  ${IfNot} ${Errors}
    StrCpy $ConFirma 0
  ${EndIf}
  ClearErrors
FunctionEnd

Function OfrecerFirma
  ; El texto de bienvenida ocupa casi toda la página: se lo acorta para que la casilla no quede debajo.
  System::Call '*(i 0, i 0, i 195, i 80) p .r0'
  System::Call 'user32::MapDialogRect(p $mui.WelcomePage, p r0)'
  System::Call '*$0(i, i, i .r1, i .r2)'
  System::Free $0
  System::Call 'user32::SetWindowPos(p $mui.WelcomePage.Text, p 0, i 0, i 0, i r1, i r2, i 0x16)'
  ${NSD_CreateCheckbox} 120u 130u 195u 12u "$(FIRMAR)"
  Pop $Casilla
  SetCtlColors $Casilla "" "${MUI_BGCOLOR}"
  ${NSD_SetState} $Casilla $ConFirma
  ${NSD_CreateLabel} 132u 143u 183u 24u "$(FIRMAR_QUE)"
  Pop $0
  SetCtlColors $0 "606060" "${MUI_BGCOLOR}"
FunctionEnd

Function AnotarFirma
  ${NSD_GetState} $Casilla $ConFirma
FunctionEnd

; Windows 11 puede abrir la página de Pidi; Windows 10, la general de aplicaciones predeterminadas.
Function ElegirPredeterminado
  ReadRegStr $0 HKLM "Software\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ${If} $0 >= 22000
    ExecShell "open" "ms-settings:defaultapps?registeredAppUser=Pidi"
  ${Else}
    ExecShell "open" "ms-settings:defaultapps"
  ${EndIf}
FunctionEnd

; --- Desinstalar ---------------------------------------------------------------------------------

Section "Uninstall"
  !insertmacro CERRAR_PIDI
  !insertmacro ESPERAR_AL_QUE_FIRMA
  !insertmacro QUITAR_FIRMA
  ; La clave de .pdf es de Windows y la comparten otros programas: solo se quita lo de Pidi.
  DeleteRegValue HKCU "${CLASES}\.pdf\OpenWithProgids" "Pidi.PDF"
  DeleteRegKey HKCU "${CLASES}\Pidi.PDF"
  DeleteRegKey HKCU "${CLASES}\Applications\pidi.exe"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Pidi"
  DeleteRegKey HKCU "Software\Pidi"
  DeleteRegKey HKCU "${RUTAS}"
  DeleteRegKey HKCU "${DESINSTALAR}"
  Delete "$SMPROGRAMS\Pidi.lnk"
  ; Archivo por archivo: nunca se borra una carpeta con cosas ajenas adentro.
  Delete "$INSTDIR\pidi.exe"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\LICENCIAS.txt"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  !insertmacro AVISAR_AL_EXPLORADOR
SectionEnd
