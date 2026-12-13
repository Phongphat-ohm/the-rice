; The Rice — Custom Maintenance Page (Update / Repair / Reinstall + Optional Factory Clean)

!include nsDialogs.nsh
!include LogicLib.nsh

Var hMaintDialog
Var hRadioUpdate
Var hRadioRepair
Var hRadioReinstall
Var hCleanCheck

Function MaintenancePageCreate
  ; Only show on subsequent runs in interactive GUI mode
  ${If} $IsExistingInstall <> 1
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
  ${OrIf} ${Silent}
    Abort
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "$(TR_MAINT_TITLE)" "$(TR_MAINT_SUBTITLE)"

  nsDialogs::Create 1018
  Pop $hMaintDialog
  ${If} $hMaintDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 20u "$(TR_MAINT_INFO)"
  Pop $0

  ; 1. Update
  ${NSD_CreateRadioButton} 8u 24u 95% 12u "$(TR_OPT_UPDATE)"
  Pop $hRadioUpdate
  ${NSD_OnClick} $hRadioUpdate MaintenanceModeChanged
  ${NSD_CreateLabel} 22u 37u 90% 18u "$(TR_OPT_UPDATE_DESC)"
  Pop $0

  ; 2. Repair
  ${NSD_CreateRadioButton} 8u 58u 95% 12u "$(TR_OPT_REPAIR)"
  Pop $hRadioRepair
  ${NSD_OnClick} $hRadioRepair MaintenanceModeChanged
  ${NSD_CreateLabel} 22u 71u 90% 18u "$(TR_OPT_REPAIR_DESC)"
  Pop $0

  ; 3. Reinstall
  ${NSD_CreateRadioButton} 8u 92u 95% 12u "$(TR_OPT_REINSTALL)"
  Pop $hRadioReinstall
  ${NSD_OnClick} $hRadioReinstall MaintenanceModeChanged
  ${NSD_CreateLabel} 22u 105u 90% 14u "$(TR_OPT_REINSTALL_DESC)"
  Pop $0

  ; Optional Factory Clean checkbox (only enabled when Reinstall is selected)
  ${NSD_CreateCheckbox} 22u 121u 92% 14u "$(TR_OPT_FACTORY_CLEAN)"
  Pop $hCleanCheck

  ; Apply default radio selection based on version comparison
  ${If} $MaintMode == "update"
    ${NSD_Check} $hRadioUpdate
    EnableWindow $hCleanCheck 0
  ${ElseIf} $MaintMode == "reinstall"
    ${NSD_Check} $hRadioReinstall
    EnableWindow $hCleanCheck 1
    ${If} $DoFactoryClean = 1
      ${NSD_Check} $hCleanCheck
    ${EndIf}
  ${Else}
    ${NSD_Check} $hRadioRepair
    EnableWindow $hCleanCheck 0
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function MaintenanceModeChanged
  Pop $0
  ${NSD_GetState} $hRadioReinstall $1
  ${If} $1 = ${BST_CHECKED}
    EnableWindow $hCleanCheck 1
  ${Else}
    ${NSD_Uncheck} $hCleanCheck
    EnableWindow $hCleanCheck 0
  ${EndIf}
FunctionEnd

Function MaintenancePageLeave
  ${NSD_GetState} $hRadioUpdate $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $MaintMode "update"
    StrCpy $DoFactoryClean 0
    Return
  ${EndIf}

  ${NSD_GetState} $hRadioRepair $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $MaintMode "repair"
    StrCpy $DoFactoryClean 0
    Return
  ${EndIf}

  StrCpy $MaintMode "reinstall"
  ${NSD_GetState} $hCleanCheck $0
  ${If} $0 = ${BST_CHECKED}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(TR_CONFIRM_CLEAN)" IDYES +2
      Abort
    StrCpy $DoFactoryClean 1
  ${Else}
    StrCpy $DoFactoryClean 0
  ${EndIf}
FunctionEnd

Function DirectoryPagePre
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
  ${OrIf} $MaintMode == "update"
  ${OrIf} $MaintMode == "repair"
    Abort
  ${EndIf}
FunctionEnd

Function PreInstallMaintenanceActions
  ; Format timestamp YYYYMMDD_HHMMSS using FileFunc's GetTime
  ${GetTime} "" "L" $0 $1 $2 $3 $4 $5 $6
  ; $0=day, $1=month, $2=year, $4=hour, $5=min, $6=sec
  StrCpy $BackupStamp "$2$1$0_$4$5$6"

  ${If} $MaintMode == "update"
    IfFileExists "$LOCALAPPDATA\${BUNDLEID}\db\therice.db" 0 +4
      DetailPrint "$(TR_BACKUP_DETAIL)"
      CreateDirectory "$LOCALAPPDATA\${BUNDLEID}\backups"
      CopyFiles /SILENT "$LOCALAPPDATA\${BUNDLEID}\db\therice.db" "$LOCALAPPDATA\${BUNDLEID}\backups\therice_preupdate_$BackupStamp.db"
  ${ElseIf} $MaintMode == "reinstall"
  ${AndIf} $DoFactoryClean = 1
    IfFileExists "$LOCALAPPDATA\${BUNDLEID}\db\therice.db" 0 +4
      DetailPrint "$(TR_BACKUP_DETAIL)"
      CreateDirectory "$LOCALAPPDATA\${BUNDLEID}\backups"
      CopyFiles /SILENT "$LOCALAPPDATA\${BUNDLEID}\db\therice.db" "$LOCALAPPDATA\${BUNDLEID}\backups\therice_preclean_$BackupStamp.db"
    DetailPrint "$(TR_CLEAN_DETAIL)"
    Delete "$LOCALAPPDATA\${BUNDLEID}\db\therice.db"
    Delete "$LOCALAPPDATA\${BUNDLEID}\db\therice.db-wal"
    Delete "$LOCALAPPDATA\${BUNDLEID}\db\therice.db-shm"
  ${EndIf}
FunctionEnd
