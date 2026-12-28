; Bo cai iFindfont, dong goi bang NSIS 3. Khong goi truc tiep: scripts/phat_hanh.py truyen PHIEN_BAN, NGUON, DICH.
; Cai rieng cho tung nguoi dung nen khong hoi quyen quan tri.
Unicode true
ManifestDPIAware true
SetCompressor lzma
!include MUI2.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

!define KHOA_GO "Software\Microsoft\Windows\CurrentVersion\Uninstall\iFindfont"

Name "iFindfont"
OutFile "${DICH}"
InstallDir "$LOCALAPPDATA\Programs\iFindfont"
InstallDirRegKey HKCU "Software\iFindfont" "ThuMucCai"
RequestExecutionLevel user
BrandingText "iFindfont ${PHIEN_BAN}"
VIProductVersion "${PHIEN_BAN}.0"
VIAddVersionKey "ProductName" "iFindfont"
VIAddVersionKey "FileDescription" "Bộ cài iFindfont"
VIAddVersionKey "FileVersion" "${PHIEN_BAN}"
VIAddVersionKey "ProductVersion" "${PHIEN_BAN}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "..\app\icons\icon.ico"
!define MUI_UNICON "..\app\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\iFindfont.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Mở iFindfont"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"

; Windows khoa file exe dang chay, nen phai dong app truoc.
!macro CHO_DONG_APP un
Function ${un}ChoDongApp
  thu_lai:
  FindWindow $0 "IFindfontWindow"
  ${If} $0 <> 0
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "iFindfont đang mở. Đóng app rồi bấm Retry (Thử lại)." /SD IDCANCEL IDRETRY thu_lai
    Abort
  ${EndIf}
FunctionEnd
!macroend
!insertmacro CHO_DONG_APP ""
!insertmacro CHO_DONG_APP "un."

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "iFindfont cần Windows 10 hoặc 11 bản 64 bit." /SD IDOK
    Abort
  ${EndIf}
  ; 40 = PF_AVX2_INSTRUCTIONS_AVAILABLE
  System::Call 'kernel32::IsProcessorFeaturePresent(i 40) i .r0'
  ${If} $0 = 0
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "CPU máy này có vẻ không hỗ trợ AVX2 nên iFindfont có thể không mở được. Vẫn cài?" /SD IDYES IDYES tiep
    Abort
    tiep:
  ${EndIf}
  Call ChoDongApp
FunctionEnd

Function un.onInit
  Call un.ChoDongApp
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "${NGUON}\iFindfont.exe"
  File "${NGUON}\LICENSE.txt"
  File "${NGUON}\THIRD_PARTY_LICENSES.txt"
  File "${NGUON}\RUST_LIBRARY_COPYRIGHT.html"
  ; Ban moi co the it file font hon ban cu.
  Delete "$INSTDIR\google_fonts\google_*.ttc"
  SetOutPath "$INSTDIR\google_fonts"
  File "${NGUON}\google_fonts\google_*.ttc"
  File "${NGUON}\google_fonts\*.txt"

  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\go_cai_dat.exe"
  CreateShortcut "$SMPROGRAMS\iFindfont.lnk" "$INSTDIR\iFindfont.exe" "" "" "" "" "" "Tìm tên font từ ảnh"
  CreateShortcut "$DESKTOP\iFindfont.lnk" "$INSTDIR\iFindfont.exe" "" "" "" "" "" "Tìm tên font từ ảnh"
  WriteRegStr HKCU "Software\iFindfont" "ThuMucCai" "$INSTDIR"
  WriteRegStr HKCU "${KHOA_GO}" "DisplayName" "iFindfont"
  WriteRegStr HKCU "${KHOA_GO}" "DisplayVersion" "${PHIEN_BAN}"
  WriteRegStr HKCU "${KHOA_GO}" "DisplayIcon" "$INSTDIR\iFindfont.exe"
  WriteRegStr HKCU "${KHOA_GO}" "Publisher" "kidphan"
  WriteRegStr HKCU "${KHOA_GO}" "URLInfoAbout" "https://github.com/kidphan/iFindfont"
  WriteRegStr HKCU "${KHOA_GO}" "UninstallString" '"$INSTDIR\go_cai_dat.exe"'
  WriteRegStr HKCU "${KHOA_GO}" "QuietUninstallString" '"$INSTDIR\go_cai_dat.exe" /S'
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${KHOA_GO}" "EstimatedSize" $0
  WriteRegDWORD HKCU "${KHOA_GO}" "NoModify" 1
  WriteRegDWORD HKCU "${KHOA_GO}" "NoRepair" 1
SectionEnd

; Chi xoa dung nhung file bo cai va app da tao ra. Font va anh cua nguoi dung khong bi dung toi.
Section "Uninstall"
  Delete "$INSTDIR\iFindfont.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_LICENSES.txt"
  Delete "$INSTDIR\RUST_LIBRARY_COPYRIGHT.html"
  Delete "$INSTDIR\google_fonts\google_*.ttc"
  Delete "$INSTDIR\google_fonts\GIAY_PHEP.txt"
  Delete "$INSTDIR\google_fonts\OFL-1.1.txt"
  Delete "$INSTDIR\google_fonts\Apache-2.0.txt"
  Delete "$INSTDIR\google_fonts\UFL-1.0.txt"
  RMDir "$INSTDIR\google_fonts"
  Delete "$INSTDIR\go_cai_dat.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\iFindfont.lnk"
  Delete "$DESKTOP\iFindfont.lnk"
  Delete "$LOCALAPPDATA\iFindfont\cai_dat.txt"
  Delete "$LOCALAPPDATA\iFindfont\chi_muc\*.ifi"
  Delete "$LOCALAPPDATA\iFindfont\chi_muc\*.tam"
  RMDir "$LOCALAPPDATA\iFindfont\chi_muc"
  RMDir "$LOCALAPPDATA\iFindfont"
  DeleteRegKey HKCU "${KHOA_GO}"
  DeleteRegKey HKCU "Software\iFindfont"
SectionEnd
