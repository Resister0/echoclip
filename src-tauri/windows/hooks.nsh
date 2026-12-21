; Echo installer hooks (Tauri NSIS).
; Before files are copied, make sure Echo's helper programs in the install folder can be replaced:
; 1. close Echo itself and its helpers (rclone / ffmpeg / ffprobe) started from this install folder,
;    a few times, because a still-closing Echo can restart rclone right after it was closed
;    (this hook runs BEFORE Tauri's own "is Echo running" check);
; 2. move any helper that is still locked out of the way (Windows allows renaming a running .exe),
;    so the new copy can always be written. The *.old files are deleted on the next update / uninstall.
; Other copies of rclone or ffmpeg on the PC are left alone.
; 16 Dec 2026: an update from inside Echo stopped with "Failed to kill Echo" (Tauri's check since CLI 2.13 asks the
; Restart Manager once, with no wait, to close whatever still holds the exe; tauri-apps/tauri#16277). Echo had just
; started the installer and was still closing: a closing process has no readable Path, so the loop above skipped it.
; Now an Echo without a readable Path is closed too, and the install waits (up to 20 s) until EchoClip.exe is free -
; a program's file can't be opened for writing while it runs - before Tauri's check.
!macro NSIS_HOOK_PREINSTALL
  ; .onInstFailed below starts EchoClip.exe by name (MAINBINARYNAME isn't defined yet where this file is included)
  !if "${MAINBINARYNAME}" != "EchoClip"
    !error "hooks.nsh: .onInstFailed starts EchoClip.exe - change the name there too"
  !endif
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
    IntCmp $1 40 echo_exe_free 0 echo_exe_free
    Sleep 500
    Goto echo_exe_wait
  echo_exe_close:
    FileClose $0
  echo_exe_free:
  !insertmacro EchoMoveAside "rclone.exe"
  !insertmacro EchoMoveAside "ffmpeg.exe"
  !insertmacro EchoMoveAside "ffprobe.exe"
!macroend

; 16 Dec 2026: an update that stops after Echo was closed (Echo quits as soon as it starts the installer; a quiet update
; closes it in the hook above) left the PC without Echo until someone started it by hand - Tauri restarts it only on
; success (.onInstSuccess). When the update asked for a restart (/R), the installed Echo is started again on failure:
; the old version, or the new one if its files were already copied.
Function .onInstFailed
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/R" $1
  IfErrors echo_failed_done
  IfFileExists "$INSTDIR\EchoClip.exe" 0 echo_failed_done
  Exec '"$INSTDIR\EchoClip.exe"'
  echo_failed_done:
FunctionEnd

; 16 Dec 2026: a file that can't be written (a folder this user may not write to, a file an antivirus holds) stops the
; install instead of being skipped: a skipped file still let the installer record the new version and restart the old
; Echo, which offered the same update again. The stop starts the installed Echo again (above).
AllowSkipFiles off

!macro EchoMoveAside NAME
  Delete "$INSTDIR\tools\${NAME}.old"
  IfFileExists "$INSTDIR\tools\${NAME}" 0 +2
    Rename "$INSTDIR\tools\${NAME}" "$INSTDIR\tools\${NAME}.old"
  Delete "$INSTDIR\tools\${NAME}.old"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\tools\*.old"
  RMDir "$INSTDIR\tools"
!macroend

; The program is EchoClip.exe now (was Echo.exe - Discord's game detection showed "Playing ECHO", a 2017 game).
; Tauri itself deletes the old exe and moves the Start menu + desktop shortcuts when the registry remembers the old
; name; this also covers the taskbar pin and installs without that registry value. The "start with Windows" entry is NOT
; written here (an installer writing a Run key looks like malware persistence to antivirus heuristics) - Echo rewrites it
; itself at every start, and the updater restarts Echo right after installing.
!macro NSIS_HOOK_POSTINSTALL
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
