param(
    [string]$Version = '1.0.0',
    [switch]$UseGnuLlvm,
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$DistDir = Join-Path $ProjectDir 'dist'
$ReleaseDir = Join-Path $DistDir "release\v$Version"
$StageDir = Join-Path $env:TEMP "dachui-photo-portable-stage-v$Version"

Write-Host "=== 开始打包《大锤看图》v$Version 双轨发行包 ==="

# 1. 运行单元测试 + 构建 Release 主程序 + 构建内嵌主程序的纯原生双击安装器
$buildArgs = @('-Release', '-Installer')
if (-not $SkipTests) { $buildArgs += '-Test' }
if ($UseGnuLlvm) { $buildArgs += '-UseGnuLlvm' }

& powershell -ExecutionPolicy Bypass -File (Join-Path $ProjectDir 'build.ps1') @buildArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$AppExe = Join-Path $DistDir 'dachui-photo-viewer.exe'
$SetupBuilt = Join-Path $DistDir 'DachuiPhotoViewer-Setup-v1.0.0-win64.exe'
$AppIco = Join-Path $ProjectDir 'assets\app-icon.ico'
$InstallPs1 = Join-Path $ProjectDir 'install.ps1'
$UninstallPs1 = Join-Path $ProjectDir 'uninstall.ps1'

foreach ($req in @($AppExe, $SetupBuilt, $AppIco, $InstallPs1, $UninstallPs1)) {
    if (-not (Test-Path $req)) {
        throw "缺少发行必要文件：$req"
    }
}

# 2. 整理发行目录
if (Test-Path $ReleaseDir) { Remove-Item -Path $ReleaseDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

$SetupName = "DachuiPhotoViewer-Setup-v$Version-win64.exe"
$PortableName = "DachuiPhotoViewer-Portable-v$Version-win64.zip"
$SetupDst = Join-Path $ReleaseDir $SetupName
$PortableDst = Join-Path $ReleaseDir $PortableName

Copy-Item -Path $SetupBuilt -Destination $SetupDst -Force

# 3. 打包绿色免安装便携版 ZIP
if (Test-Path $StageDir) { Remove-Item -Path $StageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
Copy-Item -Path $AppExe -Destination (Join-Path $StageDir 'dachui-photo-viewer.exe') -Force
Copy-Item -Path $AppIco -Destination (Join-Path $StageDir 'app-icon.ico') -Force
Copy-Item -Path $InstallPs1 -Destination (Join-Path $StageDir 'install.ps1') -Force
Copy-Item -Path $UninstallPs1 -Destination (Join-Path $StageDir 'uninstall.ps1') -Force

Compress-Archive -Path (Join-Path $StageDir '*') -DestinationPath $PortableDst -CompressionLevel Optimal -Force
Remove-Item -Path $StageDir -Recurse -Force

# 4. 生成 SHA256SUMS.txt
$ShaLines = New-Object System.Collections.Generic.List[string]
foreach ($art in @($SetupDst, $PortableDst)) {
    $hash = (Get-FileHash -Path $art -Algorithm SHA256).Hash.ToLowerInvariant()
    $fname = Split-Path -Leaf $art
    $ShaLines.Add("$hash  $fname")
}
$ShaPath = Join-Path $ReleaseDir 'SHA256SUMS.txt'
[System.IO.File]::WriteAllLines($ShaPath, $ShaLines, (New-Object System.Text.UTF8Encoding($false)))

Write-Host ''
Write-Host "=== 《大锤看图》v$Version 发行产物已就绪 ==="
Write-Host "输出目录：$ReleaseDir"
foreach ($art in @($SetupDst, $PortableDst, $ShaPath)) {
    $fi = Get-Item $art
    Write-Host ("  - {0} ({1:N2} MB / {2:N0} bytes)" -f $fi.Name, ($fi.Length / 1MB), $fi.Length)
}
Write-Host ''
Write-Host 'SHA256SUMS.txt:'
Get-Content $ShaPath | ForEach-Object { Write-Host "  $_" }
