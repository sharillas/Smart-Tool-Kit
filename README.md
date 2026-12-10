<p align="center">
  <img src="logo/smart-tool-kit.png" width="128" height="128" alt="Smart Tool-Kit">
</p>

<h1 align="center">Smart Tool-Kit</h1>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-dea584?logo=rust&logoColor=white">
  <img alt="JavaScript" src="https://img.shields.io/badge/JavaScript-f1e05a?logo=javascript&logoColor=black">
  <img alt="HTML5" src="https://img.shields.io/badge/HTML5-e34c26?logo=html5&logoColor=white">
  <img alt="CSS3" src="https://img.shields.io/badge/CSS3-1572B6?logo=css3&logoColor=white">
  <img alt="PowerShell" src="https://img.shields.io/badge/PowerShell-5391FE?logo=powershell&logoColor=white">
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri&logoColor=white">
  <img alt="Release" src="https://img.shields.io/github/v/release/sharillas/Smart-Tool-Kit?label=release">
  <img alt="Licença" src="https://img.shields.io/badge/licen%C3%A7a-MIT-blue">
</p>

**PT** · Launcher das aplicações e projetos de **sharillas**: instala, atualiza, abre e desinstala cada app a partir dos Releases do GitHub e reúne os projetos escolhidos num só sítio — com ícones, descrições e imagens retiradas de cada repositório.

**EN** · Launcher for **sharillas**'s apps and projects: installs, updates, opens and uninstalls each app from its GitHub Releases and gathers the selected projects in one place — with icons, descriptions and images pulled from each repository.

Criado por / Created by **sharillas** — [github.com/sharillas](https://github.com/sharillas)

---

## Screenshots

| APLICAÇÕES | FORKS |
| --- | --- |
| ![Aplicações](docs/screenshots/1-aplicacoes.jpg) | ![Forks](docs/screenshots/2-forks.jpg) |

| INFO DO PROJETO |
| --- |
| ![Info do projeto](docs/screenshots/3-info-projeto.jpg) |

## O que faz / What it does

- **APLICAÇÕES** — as apps com instalador: instalar, atualizar, abrir e desinstalar a partir da última release de cada repositório.
- **PROJETOS** — os projetos sem instalador, com descrição, linguagem, estrelas e imagens do próprio repositório (informação lida em direto do GitHub).
- **FORKS** — os forks selecionados, com as mesmas funcionalidades.
- **PT / EN** — interface bilingue, com tema escuro e claro.
- **Auto-update** — o próprio Smart Tool-Kit avisa quando há versão nova.

```
apps.json (este repo) ──► Smart Tool-Kit lê o catálogo
                          ├─ API do GitHub: última release de cada app
                          ├─ API do GitHub: lista de repositórios
                          ├─ Registo do Windows: o que já está instalado e em que versão
                          └─ Descarrega o instalador e corre-o em modo silencioso
```

## Download

- [**Smart-Tool-Kit-Setup.exe**](https://github.com/sharillas/Smart-Tool-Kit/releases/latest/download/Smart-Tool-Kit-Setup.exe) — instalador (Windows 10/11, 64 bits)
- [**Smart-Tool-Kit-Portable.zip**](https://github.com/sharillas/Smart-Tool-Kit/releases/latest/download/Smart-Tool-Kit-Portable.zip) — versão portable, corre sem instalar
