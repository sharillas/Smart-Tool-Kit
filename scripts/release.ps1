<#
  Smart Tool-Kit — script de release LOCAL.

  Compila a app em Windows, gera o instalador NSIS e a versão portable
  e, com -Publish, publica a release no GitHub (precisa do gh CLI autenticado).

  Uso:
    .\scripts\release.ps1              # só compila, fica tudo em app\dist
    .\scripts\release.ps1 -Publish     # compila e publica a release vX.Y.Z

  No GitHub fica apenas o source code + as releases — nada é compilado lá.
  As credenciais do ADMIN nunca entram no repositório: são definidas na
  primeira utilização da app e ficam só no computador onde é usada.

  Para lançar uma versão nova:
    1) Sobe a versão em app/src-tauri/tauri.conf.json e app/src-tauri/Cargo.toml
    2) Acrescenta a secção "## X.Y.Z" no CHANGELOG.md
    3) Corre este script (com -Publish para publicar)
#>
param(
  [switch]$Publish
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Ambiente do MSVC: o toolchain portatil esta em H:\Tools\msvc e o rustc nao o
# deteta sozinho. Se o link.exe nao estiver ja no PATH, carrega o setup.
if (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
  $vcSetup = 'H:\Tools\msvc\setup_x64.bat'
  if (Test-Path $vcSetup) {
    cmd /c "`"$vcSetup`" >nul 2>&1 && set" | ForEach-Object {
      if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path ('Env:' + $matches[1]) -Value $matches[2] }
    }
  } else {
    Write-Host "Aviso: MSVC nao encontrado ($vcSetup). Compila a partir de um shell com o MSVC no ambiente." -ForegroundColor Yellow
  }
}

# Temporarios no H: — o C: pode ficar sem espaco e o link.exe falha
# a escrever em C:\TMP (disk full -> LNK1108).
New-Item -ItemType Directory -Force 'H:\TMP' | Out-Null
$env:TMP = 'H:\TMP'; $env:TEMP = 'H:\TMP'

Write-Host "=== Versão" -ForegroundColor Cyan
$v = (Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$cargo = (Select-String -Path app/src-tauri/Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($v -ne $cargo) { throw "A versão do tauri.conf.json ($v) é diferente da do Cargo.toml ($cargo)" }
Write-Host "Smart Tool-Kit v$v"

Write-Host "=== Testes (Rust)" -ForegroundColor Cyan
cargo test --manifest-path app/src-tauri/Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "Testes falharam" }

Write-Host "=== Dependências (npm)" -ForegroundColor Cyan
Push-Location app
npm ci
if ($LASTEXITCODE -ne 0) { throw "npm ci falhou" }

Write-Host "=== Compilar instalador (NSIS)" -ForegroundColor Cyan
npx tauri build --bundles nsis
if ($LASTEXITCODE -ne 0) { throw "tauri build falhou" }
Pop-Location

Write-Host "=== Preparar ficheiros" -ForegroundColor Cyan
New-Item -ItemType Directory -Force app/dist | Out-Null
Remove-Item app/dist/* -Force -ErrorAction SilentlyContinue
$setup = Get-ChildItem app/src-tauri/target/release/bundle/nsis/*-setup.exe | Select-Object -First 1
if (-not $setup) { throw 'Instalador NSIS não encontrado' }
Copy-Item $setup.FullName app/dist/Smart-Tool-Kit-Setup.exe
Copy-Item $setup.FullName "app/dist/Smart-Tool-Kit-Setup-$v.exe"

# Portable: o exe compilado corre sem instalar (precisa do WebView2 Runtime,
# já incluído no Windows 10/11).
$bin = Get-ChildItem app/src-tauri/target/release/smart-tool-kit.exe | Select-Object -First 1
if (-not $bin) { throw 'Executável não encontrado' }
Copy-Item $bin.FullName app/dist/Smart-Tool-Kit-Portable.exe
Compress-Archive -Path app/dist/Smart-Tool-Kit-Portable.exe -DestinationPath app/dist/Smart-Tool-Kit-Portable.zip -Force


# Notas da versão: secção "## X.Y.Z" do CHANGELOG.md
$lines = Get-Content CHANGELOG.md -Encoding utf8
$out = @(); $inside = $false
foreach ($l in $lines) {
  if ($l -match '^##\s+v?(\S+)') { $inside = ($Matches[1] -eq $v); continue }
  if ($inside) { $out += $l }
}
$notes = ($out -join "`n").Trim()
if (-not $notes) { $notes = "Smart Tool-Kit v$v" }
$notes | Out-File -Encoding utf8 app/dist/notes.md

Write-Host ""
Get-ChildItem app/dist | Select-Object Name, @{n='MB'; e={ [math]::Round($_.Length / 1MB, 1) }} | Format-Table -AutoSize

if (-not $Publish) {
  Write-Host "Compilado. Para publicar no GitHub: .\scripts\release.ps1 -Publish" -ForegroundColor Yellow
  exit 0
}

Write-Host "=== Publicar release v$v no GitHub" -ForegroundColor Cyan
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
  throw "O gh CLI não está instalado ou não está no PATH (https://cli.github.com)."
}
$repo = git remote get-url origin 2>$null
if (-not $repo) { throw "Sem remote 'origin'. Liga o repositório primeiro: git remote add origin https://github.com/sharillas/Smart-Tool-Kit.git" }

$files = @(
  "app/dist/Smart-Tool-Kit-Setup.exe",
  "app/dist/Smart-Tool-Kit-Setup-$v.exe",
  "app/dist/Smart-Tool-Kit-Portable.exe",
  "app/dist/Smart-Tool-Kit-Portable.zip"
)
# PS 5.1 não tem $PSNativeCommandUseErrorActionPreference: sem isto, o stderr
# do gh (ex.: "release not found") torna-se erro fatal com -ErrorActionPreference Stop.
$prevEA = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
gh release view "v$v" *> $null
$exists = $LASTEXITCODE -eq 0
if ($exists) {
  Write-Host "A release v$v já existe — a publicar só os ficheiros em falta (gh release upload)." -ForegroundColor Yellow
  gh release upload "v$v" $files --clobber
  if ($LASTEXITCODE -ne 0) { $ErrorActionPreference = $prevEA; throw "gh release upload falhou" }
} else {
  gh release create "v$v" $files --title "Smart Tool-Kit v$v" --notes-file app/dist/notes.md
  if ($LASTEXITCODE -ne 0) { $ErrorActionPreference = $prevEA; throw "gh release create falhou" }
}
$ErrorActionPreference = $prevEA

Write-Host "Release v$v publicada: https://github.com/sharillas/Smart-Tool-Kit/releases/tag/v$v" -ForegroundColor Green
