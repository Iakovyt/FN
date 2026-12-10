Unicode true
RequestExecutionLevel admin
Name "FN 2.0.1 - Hydra hotfix"
!ifdef PATCH_ONLY
OutFile "FN_2.0.1_x64-update.exe"
!else
OutFile "FN_2.0.1_x64-setup.exe"
!endif
Icon "fn.ico"
SetCompressor zlib
VIProductVersion "2.0.1.0"
VIAddVersionKey "ProductName" "FN Hydra hotfix"
VIAddVersionKey "FileDescription" "FN 2.0.1 Hydra hotfix installer"
VIAddVersionKey "FileVersion" "2.0.1.0"
VIAddVersionKey "LegalCopyright" "FN contributors"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "MUI2.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FN"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Function FindFN
  ReadRegStr $INSTDIR HKLM "${KEY}" "InstallLocation"
  ${If} $INSTDIR == ""
    SetRegView 32
    ReadRegStr $INSTDIR HKLM "${KEY}" "InstallLocation"
    ${If} $INSTDIR == ""
      SetRegView 64
    ${EndIf}
  ${EndIf}
  StrCpy $1 $INSTDIR 1
  ${If} $1 == '$\"'
    StrCpy $INSTDIR $INSTDIR -1 1
  ${EndIf}
FunctionEnd

Section
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Этот установщик предназначен для Windows x64."
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetRegView 64
  Call FindFN
  ${If} $INSTDIR == ""
!ifdef PATCH_ONLY
    MessageBox MB_ICONSTOP "Этот файл обновляет уже установленную версию FN 2.0.0."
    SetErrorLevel 1
    Abort
!else
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    SetCompress off
    File /oname=FN-original.exe "FN-original.exe"
    SetCompress auto
    DetailPrint "Установка базовой версии FN 2.0.0..."
    ClearErrors
    ExecWait '"$PLUGINSDIR\FN-original.exe" /S' $0
    ${If} ${Errors}
    ${OrIf} $0 != 0
      MessageBox MB_ICONSTOP "Базовая установка FN завершилась с ошибкой: $0."
      SetErrorLevel 1
      Abort
    ${EndIf}
    SetRegView 64
    Call FindFN
!endif
  ${EndIf}
  ReadRegStr $0 HKLM "${KEY}" "DisplayVersion"
  ${If} $INSTDIR == ""
  ${OrIf} $0 != "2.0.0"
    MessageBox MB_ICONSTOP "Не найдена зарегистрированная установка FN 2.0.0. Файлы не изменены."
    SetErrorLevel 1
    Abort
  ${EndIf}
  IfFileExists "$INSTDIR\fn-app.exe" found notfound
  notfound:
    MessageBox MB_ICONSTOP "Не найден fn-app.exe. Файлы не изменены."
    SetErrorLevel 1
    Abort
  found:
  IfFileExists "$INSTDIR\fn-app.hydrafix.backup.exe" collision
  IfFileExists "$INSTDIR\fn-app.hydrafix.new.exe" collision
  Goto stage
  collision:
    MessageBox MB_ICONSTOP "Исправление уже установлено или осталась резервная копия. Файлы не изменены."
    SetErrorLevel 1
    Abort
  stage:
    SetOutPath "$INSTDIR"
    ClearErrors
    SetOverwrite off
    File /oname=fn-app.hydrafix.new.exe "fn-app.hydrafix.exe"
    IfErrors stagefailed
    IfFileExists "$INSTDIR\WebView2Loader.dll" loader_ready
    ClearErrors
    File "WebView2Loader.dll"
    IfErrors stagefailed
  loader_ready:
    ClearErrors
    Rename "$INSTDIR\fn-app.exe" "$INSTDIR\fn-app.hydrafix.backup.exe"
    IfErrors busy
    ClearErrors
    Rename "$INSTDIR\fn-app.hydrafix.new.exe" "$INSTDIR\fn-app.exe"
    IfErrors restore
    WriteRegStr HKLM "${KEY}" "DisplayVersion" "2.0.1"
    DetailPrint "Обновление Hydra установлено. Настройки FN сохранены."
    Goto done
  stagefailed:
    Delete "$INSTDIR\fn-app.hydrafix.new.exe"
    MessageBox MB_ICONSTOP "Не удалось записать новый файл FN. Текущая версия не заменена."
    SetErrorLevel 1
    Abort
  busy:
    Delete "$INSTDIR\fn-app.hydrafix.new.exe"
    MessageBox MB_ICONSTOP "Не удалось заменить FN. Полностью закройте его, в том числе в трее, и запустите установщик заново."
    SetErrorLevel 1
    Abort
  restore:
    ClearErrors
    Rename "$INSTDIR\fn-app.hydrafix.backup.exe" "$INSTDIR\fn-app.exe"
    IfErrors restorefailed
    Delete "$INSTDIR\fn-app.hydrafix.new.exe"
    MessageBox MB_ICONSTOP "Не удалось установить обновление. Исходная версия восстановлена."
    SetErrorLevel 1
    Abort
  restorefailed:
    MessageBox MB_ICONSTOP "Не удалось установить обновление. Исходный файл сохранён как fn-app.hydrafix.backup.exe."
    SetErrorLevel 1
    Abort
  done:
SectionEnd
