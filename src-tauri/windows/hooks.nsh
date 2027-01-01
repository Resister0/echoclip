; Echo installer hooks (Tauri NSIS).
; Before files are copied, make sure Echo's helper programs in the install folder can be replaced:
; 1. close Echo itself and its helpers (rclone / ffmpeg / ffprobe) started from this install folder,
;    a few times, because a still-closing Echo can restart rclone right after it was closed
;    (this hook runs BEFORE Tauri's own "is Echo running" check);
; 2. ask for every file this setup writes whether it can be replaced, before the first one is written, and move the ones that are
;    still locked out of the way (Windows allows renaming a running .exe), so the new copy can always be written. One that can't
;    even be renamed stops the setup there, with the installed Echo whole. The *.old files go when everything was written.
; Other copies of rclone or ffmpeg on the PC are left alone.
; 16 Dec 2026: an update from inside Echo stopped with "Failed to kill Echo" (Tauri's check since CLI 2.13 asks the
; Restart Manager once, with no wait, to close whatever still holds the exe; tauri-apps/tauri#16277). Echo had just
; started the installer and was still closing: a closing process has no readable Path, so the loop above skipped it.
; Now an Echo without a readable Path is closed too, and the install waits (up to 20 s) until EchoClip.exe is free -
; a program's file can't be opened for writing while it runs - before Tauri's check.
;
; 24 Dec 2026: an update that looks like a restart. With "/S /UPDATE /SWAP=update-<number> /D=<Echo's folder>" nothing of the
; installed Echo is touched and nothing is closed: the new files go into that folder below Echo's, and the Echo that asked
; for it, which stays open, exchanges the files itself when all of them are there (prototype-native/src/setup/updrun.rs and
; updswap.rs). How: PREINSTALL turns $INSTDIR to the new folder, so the template's own steps - the "is Echo running"
; check, the files, the uninstaller - all mean that one, and POSTINSTALL turns it back and puts the registry right.
; The shortcuts aren't touched: /UPDATE makes none, and none points into the new folder. Every other start of this
; setup (by hand, winget, /P or /S with /R from Echo 2.0.63 and older) goes the way below as before.
; A new file in the installer (ci/public-build.yml "resources") needs its line in EchoFiles.
; Raising the Tauri CLI: read that everything the template's "Section Install" writes still goes through $INSTDIR, and that
; each registry value with a path in it is put right in EchoStageEnd.
; The mark in the version details tells Echo that this setup can do it (updswap.rs `knows`).
VIAddVersionKey "Comments" "EchoSwap1"
; the new files' folder ("" = an ordinary install), Echo's folder, and the version Windows' list of programs shows
Var EchoStage
Var EchoHome
Var EchoWas
; what the name of a file moved out of the way ends with: "<number>.old" ("" = nothing was moved)
Var EchoAside
; "1" = the setup stops before it closed Echo: nobody has to start it again
Var EchoKept

!macro NSIS_HOOK_PREINSTALL
  ${GetParameters} $0
  ${GetOptions} $0 "/SWAP=" $EchoStage
  ${If} $EchoStage != ""
    !insertmacro EchoStageBegin
  ${Else}
    !insertmacro EchoHomeAgain
    !insertmacro EchoCloseAndMakeRoom
  ${EndIf}
  ClearErrors
!macroend

!macro EchoStageBegin
  StrCpy $EchoHome $INSTDIR
  ReadRegStr $EchoWas SHCTX "${UNINSTKEY}" "DisplayVersion"
  StrCpy $INSTDIR "$EchoHome\$EchoStage"
  ; Echo took an older one away: one that is still there is held by something, and could be a mix
  ${If} ${FileExists} "$INSTDIR\*.*"
    Abort
  ${EndIf}
  CreateDirectory "$INSTDIR"
  SetOutPath "$INSTDIR"
!macroend

; the last step: "ready.txt" with the version and the number of files says that everything before it was written. Echo counts them
; again (updswap.rs `whole`): a virus scanner may take one away in between
!macro EchoStageEnd
  StrCpy $0 $INSTDIR
  StrCpy $INSTDIR $EchoHome
  SetOutPath "$INSTDIR"
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  ; Echo writes the new version there once it is the one in place
  ${If} $EchoWas != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" $EchoWas
  ${EndIf}
  ${GetSize} "$0" "/S=0B /G=1" $2 $3 $4
  ClearErrors
  FileOpen $1 "$0\ready.txt" w
  ${IfNot} ${Errors}
    FileWrite $1 "${VERSION}$\r$\n$3"
    FileClose $1
  ${EndIf}
!macroend

; A cut in the setup's last moment (between the template's registry values and EchoStageEnd) left the new files' folder as the install
; folder: then it's the one above.
!macro EchoHomeAgain
  ${GetFileName} "$INSTDIR" $0
  StrCpy $0 $0 7
  ${If} $0 == "update-"
    ${GetParent} "$INSTDIR" $0
    ${If} ${FileExists} "$0\uninstall.exe"
    ${OrIf} ${FileExists} "$0\update-swap.json"
      StrCpy $INSTDIR $0
      SetOutPath "$INSTDIR"
    ${EndIf}
  ${EndIf}
!macroend

; the files this setup writes besides EchoClip.exe (waited for in EchoCloseAndMakeRoom, and checked by the template). The last three
; are in the dev channel's setup only
!macro EchoFiles STEP
  !insertmacro EchoFile ${STEP} "libmpv-2.dll"
  !insertmacro EchoFile ${STEP} "tools\ffmpeg.exe"
  !insertmacro EchoFile ${STEP} "tools\ffprobe.exe"
  !insertmacro EchoFile ${STEP} "tools\rclone.exe"
  !insertmacro EchoFile ${STEP} "vulkan\vulkan-1.dll"
  !insertmacro EchoFile ${STEP} "vulkan\VulkanRT-License.txt"
  !insertmacro EchoFile ${STEP} "uninstall.exe"
  !insertmacro EchoFile ${STEP} "msvcp140.dll"
  !insertmacro EchoFile ${STEP} "vcruntime140.dll"
  !insertmacro EchoFile ${STEP} "vcruntime140_1.dll"
!macroend
!macro EchoFile STEP NAME
  StrCpy $0 "$INSTDIR\${NAME}"
  Call ${STEP}
!macroend

; $3 = 1: an update somebody clicked (/P, a small window), and Echo ended by itself for it
Function EchoClicked
  StrCpy $3 0
  IfSilent echo_clicked_done
  Push $0
  Push $1
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/P" $1
  IfErrors +2
    StrCpy $3 1
  ClearErrors
  Pop $1
  Pop $0
  echo_clicked_done:
FunctionEnd

; The setup stops here, before its first file. An update somebody clicked has a small window (/P): after an Abort that stays open, and
; .onInstFailed only comes when it's closed by hand, so Echo was gone until then. It closes by itself, and the installed Echo is back.
Function EchoStop
  Call EchoClicked
  IntCmp $3 0 echo_stop_plain
  Call EchoBack
  HideWindow
  Quit
  echo_stop_plain:
  Abort
FunctionEnd

; $0 = a file. Goes on when it can be written, or at least renamed. Else it waits 5 s (a virus scanner), asks (NSIS' own text, in the
; setup's language; without a window: no), and stops the setup.
; 24 Dec 2026: the template writes EchoClip.exe first. A libmpv-2.dll that something held stopped the setup after that, and the new
; Echo was started with the old files next to it.
Function EchoCanReplace
  StrCpy $1 0
  echo_can_again:
  IfFileExists $0 0 echo_can_yes
  ClearErrors
  FileOpen $2 $0 a
  IfErrors echo_can_rename
  FileClose $2
  Goto echo_can_yes
  echo_can_rename:
  ; opened only to ask, nothing changes: 0x10000 = DELETE, what a rename needs too, 7 = everybody else may go on, 3 = no new file
  System::Call 'kernel32::CreateFileW(w r0, i 0x10000, i 7, p 0, i 3, i 0, p 0) p .r2'
  IntCmp $2 -1 echo_can_wait
  System::Call 'kernel32::CloseHandle(p r2)'
  Goto echo_can_yes
  echo_can_wait:
  IntOp $1 $1 + 1
  IntCmp $1 10 echo_can_ask 0 echo_can_ask
  echo_can_nap:
  Sleep 500
  Goto echo_can_again
  echo_can_ask:
  ; no question in a clicked update: Echo is gone until it's answered, and nobody may be looking. It waits twice as long instead
  Call EchoClicked
  ${If} $3 = 1
    IntCmp $1 20 0 echo_can_nap 0
    Call EchoStop
  ${EndIf}
  MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(^FileError_NoIgnore)" /SD IDCANCEL IDRETRY echo_can_again
  Call EchoStop
  echo_can_yes:
  ClearErrors
FunctionEnd

; $0 = a file, after EchoCanReplace said yes for all of them. One that is still in use gets another name.
Function EchoMoveHeld
  IfFileExists $0 0 echo_held_done
  ClearErrors
  FileOpen $2 $0 a
  IfErrors echo_held_aside
  FileClose $2
  Goto echo_held_done
  echo_held_aside:
  ClearErrors
  Rename $0 "$0.$EchoAside"
  IfErrors 0 echo_held_done
  Call EchoStop
  echo_held_done:
  ClearErrors
FunctionEnd

; $0 = a file. The setup stopped: what was moved away and never written gets its name back.
Function EchoPutBack
  IfFileExists $0 echo_back_done
  Rename "$0.$EchoAside" $0
  echo_back_done:
  ClearErrors
FunctionEnd

; an Echo that ended by itself for this may still be closing: one started now would hand over to it and end, and then none runs. 20 s at most
Function EchoGone
  StrCpy $1 0
  echo_gone_again:
  IfFileExists "$INSTDIR\EchoClip.exe" 0 echo_gone_yes
  ClearErrors
  FileOpen $2 "$INSTDIR\EchoClip.exe" a
  IfErrors 0 echo_gone_close
  IntOp $1 $1 + 1
  IntCmp $1 40 echo_gone_yes 0 echo_gone_yes
  Sleep 500
  Goto echo_gone_again
  echo_gone_close:
  FileClose $2
  echo_gone_yes:
  ClearErrors
FunctionEnd

; $0 = a folder: stops the setup when its drive has less than 600 MB free. (The test, nsis-hook-test.sh, builds one that wants more
; than any drive has.)
!ifndef ECHO_ROOM_MB
  !define ECHO_ROOM_MB 600
!endif
Function EchoHasRoom
  StrCpy $1 0
  System::Call 'kernel32::GetDiskFreeSpaceExW(w r0, *l .r1, p 0, p 0) i .r2'
  IntCmp $2 0 echo_room_done
  System::Int64Op $1 / 1048576
  Pop $1
  IntCmp $1 ${ECHO_ROOM_MB} echo_room_done 0 echo_room_done
  Call EchoClicked
  ${If} $3 = 1
    ; Echo comes back first, then the reason
    Push $0
    Call EchoGone
    Call EchoBack
    Pop $0
  ${EndIf}
  StrCpy $EchoKept 1
  MessageBox MB_OK|MB_ICONSTOP "Echo needs 600 MB of free space for this. Make some room on $0 and try again." /SD IDOK
  ${If} $3 = 1
    HideWindow
    Quit
  ${EndIf}
  Abort
  echo_room_done:
FunctionEnd

!macro EchoCloseAndMakeRoom
  ; .onInstFailed below starts EchoClip.exe by name (MAINBINARYNAME isn't defined yet where this file is included)
  !if "${MAINBINARYNAME}" != "EchoClip"
    !error "hooks.nsh: .onInstFailed starts EchoClip.exe - change the name there too"
  !endif
  ; Room first, before Echo is closed: this setup unpacks about 450 MB into the temp folder while it writes, and empties each installed
  ; file before it has the new one. On a full drive that left an EchoClip.exe of 0 bytes. (24 Dec 2026. Asked only when there is an
  ; Echo to lose; a drive that doesn't say how much is free goes on.)
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $0 $TEMP
    Call EchoHasRoom
    StrCpy $0 $INSTDIR
    Call EchoHasRoom
  ${EndIf}
  ; the install folder reaches PowerShell through the environment, not inside its quotes: C:\Users\O'Brien broke the
  ; script (nothing was closed) and -like read [ ] as wildcards (17 Dec 2026, bug hunt 2 W7)
  System::Call 'Kernel32::SetEnvironmentVariable(t "ECHO_DIR", t "$INSTDIR\")i'
  nsExec::Exec `powershell -NoProfile -ExecutionPolicy Bypass -Command "$$d=$$env:ECHO_DIR; for($$i=0; $$i -lt 10; $$i++){ $$p = Get-Process echo,EchoClip,rclone,ffmpeg,ffprobe -ErrorAction SilentlyContinue | Where-Object { ($$_.Path -and $$_.Path.StartsWith($$d, [StringComparison]::OrdinalIgnoreCase)) -or (-not $$_.Path -and @('echo','EchoClip') -contains $$_.ProcessName) }; if(-not $$p){ break }; $$p | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500 }"`
  Pop $0
  Sleep 500
  StrCpy $1 0
  echo_exe_wait:
    IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 echo_exe_free
    ClearErrors
    FileOpen $0 "$INSTDIR\${MAINBINARYNAME}.exe" a
    IfErrors 0 echo_exe_close
    IntOp $1 $1 + 1
    IntCmp $1 40 echo_exe_held 0 echo_exe_held
    Sleep 500
    Goto echo_exe_wait
  echo_exe_held:
    ; a clicked update's Echo ended by itself: this is one with admin rights, of another account, or a virus scanner. The template would
    ; stop with its window open and no Echo
    Call EchoClicked
    IntCmp $3 0 echo_exe_free
    Call EchoStop
  echo_exe_close:
    FileClose $0
  echo_exe_free:
  !insertmacro EchoFiles EchoCanReplace
  System::Call 'kernel32::GetTickCount() i .r0'
  IntFmt $EchoAside "%u.old" $0
  !insertmacro EchoFiles EchoMoveHeld
!macroend

; 16 Dec 2026: an update that stops after Echo was closed (Echo quits as soon as it starts the installer; a quiet update
; closes it in the hook above) left the PC without Echo until someone started it by hand - Tauri restarts it only on
; success (.onInstSuccess). When the update asked for a restart (/R), the installed Echo is started again on failure:
; the old version, or the new one if its files were already copied.
Function EchoBack
  ${If} $EchoAside != ""
    !insertmacro EchoFiles EchoPutBack
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/R" $1
  IfErrors echo_failed_done
  IfFileExists "$INSTDIR\EchoClip.exe" 0 echo_failed_done
  Exec '"$INSTDIR\EchoClip.exe"'
  echo_failed_done:
FunctionEnd
Function .onInstFailed
  ${If} $EchoKept == ""
    Call EchoBack
  ${EndIf}
FunctionEnd

; 16 Dec 2026: a file that can't be written (a folder this user may not write to, a file an antivirus holds) stops the
; install instead of being skipped: a skipped file still let the installer record the new version and restart the old
; Echo, which offered the same update again. The stop starts the installed Echo again (above).
AllowSkipFiles off

; Echo asks once why it is removed (prototype-native/src/setup/goodbye.rs; 25 Dec 2026). Only somebody who removes it by hand is asked: not with
; /S (winget, the Store), not with /P or /UPDATE (a setup that takes the old version away first). Echo ends itself, after 15 minutes at
; the latest, and a file that is gone or can't start doesn't stop anything.
!macro NSIS_HOOK_PREUNINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --goodbye'
    ClearErrors
  ${EndIf}
!macroend

; what an update left behind goes too: the files of the version before (*.old), and a new version's folder nobody used
!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\*.old"
  Delete "$INSTDIR\tools\*.old"
  Delete "$INSTDIR\vulkan\*.old"
  Delete "$INSTDIR\update-swap.json"
  FindFirst $0 $1 "$INSTDIR\update-*"
  ${DoWhile} $1 != ""
    ; only what an update made: it has one of these from its first file on, or nothing
    ${If} ${FileExists} "$INSTDIR\$1\${MAINBINARYNAME}.exe"
    ${OrIf} ${FileExists} "$INSTDIR\$1\ready.txt"
      RMDir /r "$INSTDIR\$1"
    ${Else}
      RMDir "$INSTDIR\$1"
    ${EndIf}
    ClearErrors
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ; from the dev channel's setup; the one for everybody doesn't know them
  Delete "$INSTDIR\msvcp140.dll"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\vcruntime140_1.dll"
  RMDir "$INSTDIR\tools"
  RMDir "$INSTDIR\vulkan"
  RMDir "$INSTDIR"
!macroend

; The program is EchoClip.exe now (was Echo.exe - Discord's game detection showed "Playing ECHO", a 2017 game).
; Tauri itself deletes the old exe and moves the Start menu + desktop shortcuts when the registry remembers the old
; name; this also covers the taskbar pin and installs without that registry value. The "start with Windows" entry is NOT
; written here (an installer writing a Run key looks like malware persistence to antivirus heuristics) - Echo rewrites it
; itself at every start, and the updater restarts Echo right after installing.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $EchoStage != ""
    !insertmacro EchoStageEnd
  ${Else}
    !insertmacro EchoNewName
    !insertmacro EchoAllWritten
  ${EndIf}
!macroend

; An ordinary install wrote every file, so an exchange that a power cut ended in the middle is over with it: its list goes, or the next
; start would look at old files between the new ones. Not earlier: a setup that stops before this leaves Echo what it needs to
; mend itself. What was moved out of the way goes too, or stays until nobody uses it any more.
!macro EchoAllWritten
  Delete "$INSTDIR\update-swap.json"
  Delete "$INSTDIR\*.old"
  Delete "$INSTDIR\tools\*.old"
  Delete "$INSTDIR\vulkan\*.old"
  ClearErrors
!macroend

!macro EchoNewName
  !if "${MAINBINARYNAME}" != "Echo"
    !insertmacro EchoRetarget "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    !insertmacro EchoRetarget "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro EchoRetarget "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${PRODUCTNAME}.lnk"
    Delete "$INSTDIR\Echo.exe"
  !endif
!macroend

!macro EchoRetarget LNK
  ${If} ${FileExists} "${LNK}"
    !insertmacro IsShortcutTarget "${LNK}" "$INSTDIR\Echo.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro SetShortcutTarget "${LNK}" "$INSTDIR\${MAINBINARYNAME}.exe"
    ${EndIf}
  ${EndIf}
!macroend
