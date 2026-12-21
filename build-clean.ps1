<#
.SYNOPSIS
    Wiki.js Scraper clean release build script for Windows.
.DESCRIPTION
    1. Removes previous build artifacts (dist, src-tauri/target, src-tauri/gen/schemas).
    2. Runs frontend build (tsc + vite) and Tauri 2.x release build + installers (NSIS, MSI).
    3. Collects only the final Windows binaries (.exe, setup.exe, .msi) and preserves .env in ./release.
    4. Deletes all intermediate build artifacts so only the clean final output remains.
#>
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $RootDir

$ReleaseDir = Join-Path $RootDir "release"
$RootEnv = Join-Path $RootDir ".env"
$ReleaseEnv = Join-Path $ReleaseDir ".env"
$DistDir = Join-Path $RootDir "dist"
$TargetDir = Join-Path $RootDir "src-tauri\target"
$SchemasDir = Join-Path $RootDir "src-tauri\gen\schemas"

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host "  Wiki.js Scraper - Clean Release Build" -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan

# 1. Preserve existing .env (root or release)
$EnvBackup = $null
if (Test-Path $RootEnv) {
    $EnvBackup = $RootEnv
    Write-Host "[1/4] 프로젝트 루트 .env 파일을 유지합니다." -ForegroundColor Gray
} elseif (Test-Path $ReleaseEnv) {
    $TempEnv = Join-Path $env:TEMP "wikijs_scraper_env_backup.tmp"
    Copy-Item -Force $ReleaseEnv $TempEnv
    $EnvBackup = $TempEnv
    Write-Host "[1/4] release\.env 파일을 백업했습니다." -ForegroundColor Gray
} else {
    Write-Host "[1/4] .env 파일이 없습니다. (공개 접근 또는 UI 직접 입력 모드로 사용 가능)" -ForegroundColor Gray
}

# 2. Clean previous build artifacts before building
Write-Host "[2/4] 이전 빌드 산출물 정리 중..." -ForegroundColor Yellow
foreach ($p in @($DistDir, $TargetDir, $SchemasDir, $ReleaseDir)) {
    if (Test-Path $p) {
        Remove-Item -Recurse -Force $p
    }
}

# 2.5. Auto-install npm dependencies if node_modules is missing (e.g. fresh git clone)
$NodeModulesDir = Join-Path $RootDir "node_modules"
if (-not (Test-Path $NodeModulesDir)) {
    $LockFile = Join-Path $RootDir "package-lock.json"
    if (Test-Path $LockFile) {
        Write-Host "[2.5/4] node_modules가 없어 npm ci를 실행합니다..." -ForegroundColor Yellow
        & npm ci
    } else {
        Write-Host "[2.5/4] node_modules가 없어 npm install을 실행합니다..." -ForegroundColor Yellow
        & npm install
    }
    if ($LASTEXITCODE -ne 0) {
        throw "NPM 의존성 설치가 실패했습니다. (exit code: $LASTEXITCODE)"
    }
}

# 3. Run clean Tauri release build (includes npm run build via beforeBuildCommand)
Write-Host "[3/4] Tauri 2.x Windows 릴리스 빌드 실행 중..." -ForegroundColor Yellow
& npx tauri build
if ($LASTEXITCODE -ne 0) {
    throw "Tauri 빌드가 실패했습니다. (exit code: $LASTEXITCODE)"
}

# 4. Collect final Windows binaries + .env into ./release
Write-Host "[4/4] 최종 Windows 바이너리 복사 및 중간 산출물 삭제 중..." -ForegroundColor Yellow
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

$MainExe = Join-Path $TargetDir "release\wikijs-scraper.exe"
if (Test-Path $MainExe) {
    Copy-Item -Force $MainExe (Join-Path $ReleaseDir "wikijs-scraper.exe")
}

$NsisDir = Join-Path $TargetDir "release\bundle\nsis"
if (Test-Path $NsisDir) {
    Get-ChildItem -Path $NsisDir -Filter "*.exe" | Copy-Item -Force -Destination $ReleaseDir
}

$MsiDir = Join-Path $TargetDir "release\bundle\msi"
if (Test-Path $MsiDir) {
    Get-ChildItem -Path $MsiDir -Filter "*.msi" | Copy-Item -Force -Destination $ReleaseDir
}

# Copy preserved .env next to wikijs-scraper.exe
if ($null -ne $EnvBackup -and (Test-Path $EnvBackup)) {
    Copy-Item -Force $EnvBackup $ReleaseEnv
    if ($EnvBackup -ne $RootEnv) {
        Remove-Item -Force $EnvBackup
    }
}

# Remove all intermediate build artifacts (keep Windows binaries in ./release and .env)
foreach ($p in @($DistDir, $TargetDir, $SchemasDir)) {
    if (Test-Path $p) {
        Remove-Item -Recurse -Force $p
    }
}

Write-Host ""
Write-Host "Clean build 완료! 최종 산출물 (release\):" -ForegroundColor Green
Get-ChildItem -Force $ReleaseDir | Select-Object Name, @{Name="Size(MB)";Expression={[math]::Round($_.Length / 1MB, 2)}}, LastWriteTime | Format-Table -AutoSize
