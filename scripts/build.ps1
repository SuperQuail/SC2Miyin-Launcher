# 本地发布构建：编译前端 + release 启动器，并自动更新 dist/SC2Miyin-Launcher.exe。
#
#     pwsh scripts/build.ps1              # 前端 + release exe + 更新 dist
#     pwsh scripts/build.ps1 -SkipUi      # 前端未改动时跳过 pnpm build，直接复用 ui/dist
#     pwsh scripts/build.ps1 -NoDist      # 只编译，不动 dist
#
# 为什么要有这个脚本：以前每次手敲 pnpm build + cargo build --features custom-protocol
# 再手动把 exe 拷进 dist，容易漏掉 custom-protocol（漏了二进制不会内嵌 ui/dist）或忘记更新 dist。
# 这里把三件事绑成一步：release 必须带 custom-protocol；成功后原子替换 dist 里的 exe。

param(
    [switch]$SkipUi,
    [switch]$NoDist
)

# 原生命令往 stderr 写进度不算失败，统一看 $LASTEXITCODE（与 scripts/check.ps1 一致）。
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail([string]$Message) {
    Write-Host $Message -ForegroundColor Red
    exit 1
}

# whiteoutlib 的 C++ 依赖在中文代码页环境需要显式 UTF-8 与 VS 2022 生成器。
# 只在用户没设置时补默认值，避免覆盖本机已有配置。
if (-not $env:CMAKE_GENERATOR) { $env:CMAKE_GENERATOR = 'Visual Studio 17 2022' }
if (-not $env:CXXFLAGS) { $env:CXXFLAGS = '-utf-8' }
if (-not $env:CFLAGS) { $env:CFLAGS = '-utf-8' }

if (-not $SkipUi) {
    Write-Host '=== 前端构建（tsc + vite）===' -ForegroundColor Cyan
    pnpm -C ui build
    if ($LASTEXITCODE -ne 0) { Fail '前端构建失败。' }
}

# release 必须带 custom-protocol，否则不会把 ui/dist 内嵌进二进制。
Write-Host '=== release 启动器构建 ===' -ForegroundColor Cyan
cargo build --release -p miyin-launcher --features custom-protocol
if ($LASTEXITCODE -ne 0) { Fail 'release 构建失败。' }

$built = Join-Path $root 'target/release/miyin-launcher.exe'
if (-not (Test-Path -LiteralPath $built)) { Fail "没有找到构建产物：$built" }

if ($NoDist) {
    Write-Host "构建完成（未更新 dist）：$built" -ForegroundColor Green
    exit 0
}

$distDir = Join-Path $root 'dist'
$distExe = Join-Path $distDir 'SC2Miyin-Launcher.exe'
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

# 先拷到临时文件再替换，避免中途失败留下半个 exe；旧 exe 可能被运行中的启动器占用。
$staging = "$distExe.new"
Copy-Item -LiteralPath $built -Destination $staging -Force -ErrorAction Stop
try {
    # Windows PowerShell 5.1 的 Move-Item -Force 不能覆盖已存在文件：先移除旧 exe 再改名。
    if (Test-Path -LiteralPath $distExe) {
        Remove-Item -LiteralPath $distExe -Force -ErrorAction Stop
    }
    Move-Item -LiteralPath $staging -Destination $distExe -Force -ErrorAction Stop
} catch {
    Remove-Item -LiteralPath $staging -Force -ErrorAction SilentlyContinue
    Fail "无法覆盖 $distExe（可能正在运行，请先关闭启动器）：$_"
}

$hash = (Get-FileHash -LiteralPath $distExe -Algorithm SHA256).Hash.ToLower()
$size = (Get-Item -LiteralPath $distExe).Length
Write-Host ''
Write-Host '构建完成，已更新 dist：' -ForegroundColor Green
Write-Host "  $distExe"
Write-Host ("  {0:N0} 字节  sha256 {1}" -f $size, $hash)
