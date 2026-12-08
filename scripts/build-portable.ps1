$ErrorActionPreference = 'Stop'
$Root = Resolve-Path (Join-Path $PSScriptRoot '..')
$Manifest = Join-Path $Root 'src-launcher\Cargo.toml'

Write-Host '[1/4] Building Release binary...'
cargo build --release --manifest-path $Manifest
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$ExeSrc = Join-Path $Root 'src-launcher\target\release\douyin-launch.exe'
$DistBase = Join-Path $Root 'dist'
$PkgDir = Join-Path $DistBase 'Douyin-Web-Desktop-Portable'
$ZipPath = Join-Path $DistBase 'Douyin-Web-Desktop-Portable.zip'

if (Test-Path $PkgDir) { Remove-Item $PkgDir -Recurse -Force }
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }

Write-Host '[2/4] Assembling portable directory...'
New-Item -ItemType Directory -Force -Path (Join-Path $PkgDir 'app\userscripts') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PkgDir 'app\launcher') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PkgDir 'app\assets') | Out-Null

Copy-Item $ExeSrc (Join-Path $PkgDir 'DouyinLaunch.exe')
Copy-Item (Join-Path $Root 'app\userscripts\*.js') (Join-Path $PkgDir 'app\userscripts\')
Copy-Item (Join-Path $Root 'app\launcher\nav.js') (Join-Path $PkgDir 'app\launcher\nav.js')
Copy-Item (Join-Path $Root 'app\assets\douyin.ico') (Join-Path $PkgDir 'app\assets\douyin.ico')

@"
Douyin Web Desktop v2.0 便携包
==============================
1. 解压到任意目录（支持中文和空格路径）后，双击 DouyinLaunch.exe 即可使用。
2. 登录态、下载偏好与日志默认保存在 %LOCALAPPDATA%\DouyinWebDesktop，升级程序不丢登录。
3. 如需将所有数据保存在便携包同目录（如 U 盘），请在 DouyinLaunch.exe 同级新建一个名为 data 的空文件夹。
4. 快捷键：
   - Alt + 左方向键：返回上一页
   - F5：刷新当前页面
   - = ：开关自动跳过直播
5. 左上角鼠标移入可呼出 返回 / 刷新 / 增强设置 胶囊；右下角 ⬇ 按钮可下载当前作品六类资源。
"@ | Set-Content -Path (Join-Path $PkgDir '使用说明.txt') -Encoding UTF8

Write-Host '[3/4] Creating zip archive...'
Compress-Archive -Path "$PkgDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal

Write-Host '[4/4] Generating SHA256 manifest...'
$ShaOut = Join-Path $Root 'releases\PACKAGE_SHA256.txt'
New-Item -ItemType Directory -Force -Path (Split-Path $ShaOut) | Out-Null
$Items = Get-ChildItem -Path $PkgDir -Recurse -File | Sort-Object FullName
$Lines = @("# Douyin Web Desktop v2.0 Portable SHA256")
foreach ($it in $Items) {
  $h = (Get-FileHash $it.FullName -Algorithm SHA256).Hash.ToLower()
  $rel = $it.FullName.Substring($PkgDir.Length + 1).Replace('\', '/')
  $Lines += "$h  $rel"
}
$zipHash = (Get-FileHash $ZipPath -Algorithm SHA256).Hash.ToLower()
$Lines += "$zipHash  Douyin-Web-Desktop-Portable.zip"
$Lines | Set-Content -Path $ShaOut -Encoding UTF8

$ZipSizeMB = [math]::Round((Get-Item $ZipPath).Length / 1MB, 2)
Write-Host "DONE: $ZipPath ($ZipSizeMB MB)"
