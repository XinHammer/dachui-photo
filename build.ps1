param(
    [switch]$Release,
    [switch]$Test,
    [switch]$Installer,
    [switch]$UseGnuLlvm
)

$ErrorActionPreference = 'Stop'
$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$CargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $CargoBin) {
    $env:PATH = "$CargoBin;$env:PATH"
}

function Test-MsvcSdkReady {
    if ($env:WindowsSdkDir) {
        $found = Get-ChildItem -Path (Join-Path $env:WindowsSdkDir 'Lib') -Filter 'kernel32.lib' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { return $true }
    }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Lib'
    if (Test-Path $kitsRoot) {
        $found = Get-ChildItem -Path $kitsRoot -Filter 'kernel32.lib' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { return $true }
    }
    return $false
}

function Find-LlvmBinDir {
    $candidates = New-Object System.Collections.Generic.List[string]
    if ($env:DACHUI_LLVM_BIN) { $candidates.Add($env:DACHUI_LLVM_BIN) }
    if ($env:LLVM_HOME) { $candidates.Add((Join-Path $env:LLVM_HOME 'bin')) }

    $clangCmd = Get-Command clang.exe -ErrorAction SilentlyContinue
    if ($clangCmd) {
        $candidates.Add((Split-Path -Parent $clangCmd.Source))
    }

    if ($env:ANDROID_NDK_HOME) {
        $candidates.Add((Join-Path $env:ANDROID_NDK_HOME 'toolchains\llvm\prebuilt\windows-x86_64\bin'))
    }
    foreach ($sdkVar in @($env:ANDROID_SDK_ROOT, $env:ANDROID_HOME)) {
        if ($sdkVar -and (Test-Path (Join-Path $sdkVar 'ndk'))) {
            $ndkDirs = Get-ChildItem -Path (Join-Path $sdkVar 'ndk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending
            foreach ($d in $ndkDirs) {
                $candidates.Add((Join-Path $d.FullName 'toolchains\llvm\prebuilt\windows-x86_64\bin'))
            }
        }
    }

    foreach ($dir in $candidates) {
        if ($dir -and (Test-Path (Join-Path $dir 'clang.exe')) -and ((Test-Path (Join-Path $dir 'ld.lld.exe')) -or (Test-Path (Join-Path $dir 'lld.exe')))) {
            return $dir
        }
    }
    return $null
}

$UseFallback = $UseGnuLlvm.IsPresent -or (-not (Test-MsvcSdkReady))
$CargoToolchainArgs = @()
$TargetTripleArgs = @()
$TargetSubdir = ''

if ($UseFallback) {
    $LlvmBin = Find-LlvmBinDir
    $GnuSelfLib = Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained'
    if (-not $LlvmBin) {
        throw '未检测到 Windows MSVC SDK (kernel32.lib)，也未在 PATH / DACHUI_LLVM_BIN / LLVM_HOME / ANDROID_NDK_HOME / ANDROID_SDK_ROOT 中找到 LLVM (clang.exe + lld.exe)。请安装 Visual Studio Build Tools (Windows 10/11 SDK) 或配置 DACHUI_LLVM_BIN。'
    }
    if (-not (Test-Path (Join-Path $GnuSelfLib 'crt2.o'))) {
        throw "未找到 rustup GNU 工具链运行库：$GnuSelfLib（请运行 rustup toolchain install stable-x86_64-pc-windows-gnu && rustup target add x86_64-pc-windows-gnullvm --toolchain stable-x86_64-pc-windows-gnu）"
    }
    $TargetDir = Join-Path $env:TEMP 'dachui-photo-viewer-gnullvm-target'
    $env:PATH = "$LlvmBin;$env:PATH"
    $env:CARGO_TARGET_DIR = $TargetDir
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = (Join-Path $LlvmBin 'clang.exe')
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS = "-C link-arg=-fuse-ld=lld -C link-arg=-nostartfiles -C link-arg=$GnuSelfLib\crt2.o -L native=$GnuSelfLib"
    $CargoToolchainArgs = @('+stable-x86_64-pc-windows-gnu')
    $TargetTripleArgs = @('--target', 'x86_64-pc-windows-gnullvm')
    $TargetSubdir = 'x86_64-pc-windows-gnullvm'
} else {
    $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $ProjectDir 'target' }
}

Push-Location $ProjectDir
try {
    if ($Test) {
        & cargo @CargoToolchainArgs test --bin dachui-photo-viewer @TargetTripleArgs -- --nocapture
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    $BuildApp = $Release.IsPresent -or $Installer.IsPresent -or (-not $Test.IsPresent)
    $DistDir = Join-Path $ProjectDir 'dist'

    if ($BuildApp) {
        & cargo @CargoToolchainArgs build --release --bin dachui-photo-viewer @TargetTripleArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
        $SrcExe = if ($TargetSubdir) {
            Join-Path $TargetDir "$TargetSubdir\release\dachui-photo-viewer.exe"
        } else {
            Join-Path $TargetDir 'release\dachui-photo-viewer.exe'
        }
        $DstExe = Join-Path $DistDir 'dachui-photo-viewer.exe'
        Copy-Item $SrcExe $DstExe -Force
        $Info = Get-Item $DstExe
        Write-Host "Built: $($Info.FullName) ($([Math]::Round($Info.Length / 1MB, 2)) MB)"
    }

    if ($Installer) {
        & cargo @CargoToolchainArgs build --release --bin dachui-photo-setup --features installer @TargetTripleArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
        $SrcSetup = if ($TargetSubdir) {
            Join-Path $TargetDir "$TargetSubdir\release\dachui-photo-setup.exe"
        } else {
            Join-Path $TargetDir 'release\dachui-photo-setup.exe'
        }
        $DstSetup = Join-Path $DistDir 'DachuiPhotoViewer-Setup-v1.0.0-win64.exe'
        Copy-Item $SrcSetup $DstSetup -Force
        $SetupInfo = Get-Item $DstSetup
        Write-Host "Built Setup: $($SetupInfo.FullName) ($([Math]::Round($SetupInfo.Length / 1MB, 2)) MB)"
    }
} finally {
    Pop-Location
}
