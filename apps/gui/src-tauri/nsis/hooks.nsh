; 安装钩子：3.x 装好之后检测 1.x / 2.x，提示可以卸载（ADR-002 第 4 节）。
;
; - 只读旧版的卸载项（Inno Setup，AppId 固定），依次查 HKLM 64 位视图、HKLM 的 WOW6432Node、HKCU；
; - 只调用旧版自带的卸载程序，不自己删除旧版的任何文件和数据（旧版的卸载程序会删除整个安装目录，提示里写明）；
; - 静默安装（/S）、被动安装（/P）、更新（/UPDATE）时不弹；选过"否"以后再装也不再提示。

!define LEGACY_UNINSTALL "Microsoft\Windows\CurrentVersion\Uninstall\{B096F0C1-D105-4EF9-86E1-5E87DA884EA4}_is1"
!define LEGACY_SKIP_VALUE "SkipLegacyPrompt"

!macro NSIS_HOOK_POSTINSTALL
  Push $0 ; 旧版的卸载命令
  Push $1 ; 旧版的版本号
  Push $2

  SetRegView 64
  ReadRegDWORD $2 HKCU "${MANUPRODUCTKEY}" "${LEGACY_SKIP_VALUE}"
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $2 <> 1
    ReadRegStr $0 HKLM "Software\${LEGACY_UNINSTALL}" "UninstallString"
    ReadRegStr $1 HKLM "Software\${LEGACY_UNINSTALL}" "DisplayVersion"
    ${If} $0 == ""
      ReadRegStr $0 HKLM "Software\WOW6432Node\${LEGACY_UNINSTALL}" "UninstallString"
      ReadRegStr $1 HKLM "Software\WOW6432Node\${LEGACY_UNINSTALL}" "DisplayVersion"
    ${EndIf}
    ${If} $0 == ""
      ReadRegStr $0 HKCU "Software\${LEGACY_UNINSTALL}" "UninstallString"
      ReadRegStr $1 HKCU "Software\${LEGACY_UNINSTALL}" "DisplayVersion"
    ${EndIf}

    ; UninstallString 是带引号的路径，ExecShell 要不带引号的
    StrCpy $2 $0 1
    ${If} $2 == '"'
      StrCpy $0 $0 "" 1
      StrCpy $0 $0 -1
    ${EndIf}

    ${If} $0 != ""
    ${AndIf} ${FileExists} "$0"
      ${If} $1 != ""
        StrCpy $1 "（版本 $1）"
      ${EndIf}
      MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "检测到旧版 Bili23 Downloader$1。$\r$\n$\r$\n新版不沿用旧版的设置、下载记录和登录状态，两个版本可以同时使用，不卸载也没关系。$\r$\n$\r$\n要现在卸载旧版吗？旧版的设置和下载记录会保留，但旧版安装文件夹里的文件会一起删除，如果有视频保存在里面，请先移走。$\r$\n$\r$\n选“否”会保留旧版，以后安装新版时不再提示。" IDYES legacy_uninstall
        WriteRegDWORD HKCU "${MANUPRODUCTKEY}" "${LEGACY_SKIP_VALUE}" 1
        Goto legacy_done
      legacy_uninstall:
        ; 旧版以管理员身份安装，经 ShellExecute 启动才会弹出 UAC；用户取消时什么也不做
        ClearErrors
        ExecShellWait "open" "$0"
        ${If} ${Errors}
          MessageBox MB_OK|MB_ICONINFORMATION "旧版没有卸载。需要时可以在系统的“已安装的应用”中卸载。"
        ${EndIf}
      legacy_done:
    ${EndIf}
  ${EndIf}

  Pop $2
  Pop $1
  Pop $0
!macroend
