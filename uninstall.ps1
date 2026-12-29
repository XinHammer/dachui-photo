$ErrorActionPreference = 'Stop'

$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\DachuiPhotoViewer'
$InstalledExe = Join-Path $InstallDir 'dachui-photo-viewer.exe'
$StartMenuShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\大锤看图.lnk'
$DesktopShortcut = Join-Path $env:USERPROFILE 'Desktop\大锤看图.lnk'
$ConfigDir = Join-Path $env:APPDATA 'DachuiPhotoViewer'
$TempDir = Join-Path $env:TEMP 'DachuiPhotoViewer'

# 1. 安全关闭运行中的大锤看图进程
$running = Get-Process -Name 'dachui-photo-viewer' -ErrorAction SilentlyContinue
if ($running) {
    Write-Host '正在关闭运行中的「大锤看图」进程...'
    foreach ($p in $running) {
        try { $null = $p.CloseMainWindow() } catch {}
    }
    Start-Sleep -Milliseconds 400
    foreach ($p in $running) {
        if (-not $p.HasExited) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    Start-Sleep -Milliseconds 150
}

# 2. 调用 --unregister 清理全部 HKCU 注册表项并刷新资源管理器
if (Test-Path $InstalledExe) {
    $null = Start-Process -FilePath $InstalledExe -ArgumentList '--unregister' -Wait -PassThru
}

# 兜底清理（确保主程序已删除或离线时仍 100% 零残留）
$regPaths = @(
    'HKCU:\Software\Classes\DachuiPhotoViewer.Image',
    'HKCU:\Software\Classes\Applications\dachui-photo-viewer.exe',
    'HKCU:\Software\DachuiPhotoViewer',
    'HKCU:\Software\Classes\SystemFileAssociations\image\shell\DachuiPhotoViewer',
    'HKCU:\Software\Classes\Directory\shell\DachuiPhotoViewer',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DachuiPhotoViewer'
)
foreach ($rp in $regPaths) {
    if (Test-Path $rp) { Remove-Item -Path $rp -Recurse -Force -ErrorAction SilentlyContinue }
}
Remove-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name 'DachuiPhotoViewer' -ErrorAction SilentlyContinue
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'DachuiPhotoViewer' -ErrorAction SilentlyContinue
foreach ($ext in @('.jpg','.jpeg','.png','.webp','.bmp','.gif','.tif','.tiff','.ico')) {
    $ow = "HKCU:\Software\Classes\$ext\OpenWithProgids"
    if (Test-Path $ow) {
        Remove-ItemProperty -Path $ow -Name 'DachuiPhotoViewer.Image' -ErrorAction SilentlyContinue
    }
}

# 3. 删除开始菜单与桌面快捷方式
foreach ($lnk in @($StartMenuShortcut, $DesktopShortcut)) {
    if (Test-Path $lnk) {
        Remove-Item -Path $lnk -Force
        Write-Host "已删除快捷方式：$lnk"
    }
}

# 4. 清理用户配置目录、临时缓存目录与安装目录
foreach ($d in @($ConfigDir, $TempDir, $InstallDir)) {
    if (Test-Path $d) {
        Remove-Item -Path $d -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "已删除目录：$d"
    }
}

Write-Host ''
Write-Host '「大锤看图」已彻底卸载，HKCU 注册表、开机自启项、配置缓存与本机文件均已零残留清理完毕。'
