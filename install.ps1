param(
    [switch]$OpenSettings,
    [switch]$NoBuild
)

$ErrorActionPreference = 'Stop'
$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$SrcExe = Join-Path $ProjectDir 'dist\dachui-photo-viewer.exe'
if (-not (Test-Path $SrcExe)) {
    $LocalExe = Join-Path $ProjectDir 'dachui-photo-viewer.exe'
    if (Test-Path $LocalExe) { $SrcExe = $LocalExe }
}
$SrcIco = Join-Path $ProjectDir 'assets\app-icon.ico'
if (-not (Test-Path $SrcIco)) {
    $LocalIco = Join-Path $ProjectDir 'app-icon.ico'
    if (Test-Path $LocalIco) { $SrcIco = $LocalIco }
}

if (-not (Test-Path $SrcExe)) {
    if ($NoBuild) {
        throw "未找到已编译程序：$SrcExe（请先运行 build.ps1 -Release）"
    }
    Write-Host '未检测到 dist\dachui-photo-viewer.exe，正在自动构建 Release 版本...'
    & powershell -ExecutionPolicy Bypass -File (Join-Path $ProjectDir 'build.ps1') -Release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

if (-not (Test-Path $SrcIco)) {
    throw "未找到图标文件：$SrcIco"
}

$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\DachuiPhotoViewer'
$DstExe = Join-Path $InstallDir 'dachui-photo-viewer.exe'
$DstIco = Join-Path $InstallDir 'app-icon.ico'

# 安全覆盖升级：若已安装的进程正在运行，先温和关闭释放文件句柄
$running = Get-Process -Name 'dachui-photo-viewer' -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -eq $DstExe } catch { $false }
}
if ($running) {
    Write-Host '检测到正在运行的旧版「大锤看图」，正在安全关闭以便覆盖升级...'
    foreach ($p in $running) {
        try { $null = $p.CloseMainWindow() } catch {}
    }
    Start-Sleep -Milliseconds 450
    foreach ($p in $running) {
        if (-not $p.HasExited) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    Start-Sleep -Milliseconds 200
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Path $SrcExe -Destination $DstExe -Force
Copy-Item -Path $SrcIco -Destination $DstIco -Force

# 在当前用户开始菜单创建快捷方式（先以 ASCII 临时文件名生成 .lnk，再 Unicode 重命名，彻底规避非中文系统 ACP 下 WScript.Shell 保存中文名报错）
$StartMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
$TempShortcutPath = Join-Path $StartMenuDir 'DachuiPhotoViewer.tmp.lnk'
$ShortcutPath = Join-Path $StartMenuDir '大锤看图.lnk'
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($TempShortcutPath)
$Shortcut.TargetPath = $DstExe
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.IconLocation = "$DstIco,0"
$Shortcut.Description = 'XinHammer Native Photo Viewer'
$Shortcut.Save()
if (Test-Path $ShortcutPath) { Remove-Item -Path $ShortcutPath -Force }
Move-Item -Path $TempShortcutPath -Destination $ShortcutPath -Force

# 调用已安装 exe 完成 HKCU 系统默认应用与右键菜单注册（GUI 子系统 exe 须用 Start-Process -Wait 获取准确退出码）
$regProc = Start-Process -FilePath $DstExe -ArgumentList '--register' -Wait -PassThru
if ($regProc.ExitCode -ne 0) {
    throw "注册系统默认应用与右键菜单失败，退出码：$($regProc.ExitCode)"
}

Write-Host ''
Write-Host '=== 「大锤看图」本机安装与系统注册已完成 ==='
Write-Host "安装目录：$InstallDir"
Write-Host "主程序：  $DstExe"
Write-Host "开始菜单：$ShortcutPath"
Write-Host '已注册扩展名：.jpg .jpeg .png .webp .bmp .gif .tif .tiff .ico'
Write-Host '已注册右键菜单：图片与文件夹「用大锤看图打开」'
Write-Host ''

if ($OpenSettings) {
    Write-Host '正在打开 Windows 11 默认应用设置页（大锤看图）...'
    try {
        Start-Process 'ms-settings:defaultapps?registeredAppUser=DachuiPhotoViewer'
    } catch {
        Start-Process 'ms-settings:defaultapps'
    }
} else {
    Write-Host '提示：如需一键设为所有图片默认看图软件，可随时在软件内按 Ctrl+K 搜索「默认」，或执行：'
    Write-Host '  Start-Process "ms-settings:defaultapps?registeredAppUser=DachuiPhotoViewer"'
}
