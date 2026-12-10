//! Smart Tool-Kit — launcher das apps e projetos de sharillas.
//!
//! Fluxo: lê o catálogo (apps.json no GitHub) → para cada app pergunta à API do
//! GitHub qual é a última release → vê no registo do Windows o que está
//! instalado → descarrega e corre o instalador em modo silencioso.
//! O separador GITHUB lê a lista completa de repositórios do utilizador.

use base64::Engine;
use futures_util::StreamExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use tokio::io::AsyncWriteExt;

#[cfg(feature = "admin")]
mod admin;
#[cfg(feature = "admin")]
use admin::{get_admin, set_admin, get_github_token, set_github_token, publish_catalog};

/// Base do repositório do catálogo (apps.json + ícones).
const REPO_RAW: &str = "https://raw.githubusercontent.com/sharillas/Smart-Tool-Kit/main/";
/// Catálogo pela API do GitHub (sem a cache de 5 min do raw.githubusercontent.com).
const CATALOG_API: &str = "https://api.github.com/repos/sharillas/Smart-Tool-Kit/contents/apps.json?ref=main";
/// Quanto tempo uma resposta da API do GitHub fica em cache (limite: 60 pedidos/hora sem login).
const RELEASE_CACHE_SECS: u64 = 600;
/// Mesmo ao carregar em atualizar, uma resposta com menos disto é reutilizada.
const FORCE_MIN_SECS: u64 = 300;
/// Ícones guardados em cache durante um dia.
const ICON_CACHE_SECS: u64 = 86_400;
/// Cache da lista de repositórios: a API responde 304 com ETag, mas por segurança
/// a lista só é revalidada a cada 10 minutos mesmo com "atualizar".
const REPOS_CACHE_SECS: u64 = 600;

// ---------------------------------------------------------------- utilitários

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("SmartToolKit/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("net:{e}"))
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Nome de ficheiro seguro (só letras, números, ponto, hífen e underscore).
fn safe_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' })
        .collect();
    if n.is_empty() || n.chars().all(|c| c == '.') {
        "file".into()
    } else {
        n
    }
}

async fn fetch_json(url: &str) -> Result<Value, String> {
    fetch_json_accept(url, "application/vnd.github+json").await
}

async fn fetch_json_accept(url: &str, accept: &str) -> Result<Value, String> {
    let r = http()?
        .get(url)
        .header("Accept", accept)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("net:{e}"))?;
    let status = r.status();
    if !status.is_success() {
        if status.as_u16() == 403 || status.as_u16() == 429 {
            return Err("ratelimit".into());
        }
        return Err(format!("http:{}", status.as_u16()));
    }
    r.json::<Value>().await.map_err(|e| format!("json:{e}"))
}

fn is_allowed_download(url: &str) -> bool {
    (url.starts_with("https://github.com/") && url.contains("/releases/download/"))
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

// ---------------------------------------------------------------- catálogo

#[derive(Serialize)]
struct CatalogResult {
    catalog: Value,
    offline: bool,
    fetched_at: u64,
}

#[tauri::command]
async fn get_catalog(app: AppHandle) -> Result<CatalogResult, String> {
    // Para testar um catálogo local: SMARTTOOLKIT_CATALOG=C:\caminho\apps.json
    if let Ok(p) = std::env::var("SMARTTOOLKIT_CATALOG") {
        let txt = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let catalog = serde_json::from_str(&txt).map_err(|e| format!("json:{e}"))?;
        return Ok(CatalogResult { catalog, offline: false, fetched_at: now() });
    }

    let cache = data_dir(&app)?.join("catalog.json");
    // Primeiro pela API do GitHub (atualizada logo após cada push); o raw.githubusercontent.com
    // tem cache de 5 minutos e fica como alternativa se a API falhar (ex.: limite de pedidos).
    let fresh = match fetch_json_accept(CATALOG_API, "application/vnd.github.raw+json").await {
        Ok(v) => Ok(v),
        Err(_) => fetch_json(&format!("{REPO_RAW}apps.json")).await,
    };
    match fresh {
        Ok(catalog) => {
            let _ = std::fs::write(&cache, json!({ "at": now(), "catalog": catalog }).to_string());
            Ok(CatalogResult { catalog, offline: false, fetched_at: now() })
        }
        Err(e) => {
            let saved: Value = std::fs::read_to_string(&cache)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .ok_or_else(|| format!("nocatalog:{e}"))?;
            Ok(CatalogResult {
                catalog: saved["catalog"].clone(),
                offline: true,
                fetched_at: saved["at"].as_u64().unwrap_or(0),
            })
        }
    }
}

/// Devolve o ícone como data URL (funciona offline depois da primeira vez).
#[tauri::command]
async fn get_icon(app: AppHandle, path: String) -> Result<String, String> {
    let url = if path.starts_with("https://") { path.clone() } else { format!("{REPO_RAW}{path}") };
    let dir = data_dir(&app)?.join("icons");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(safe_name(&path));

    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|age| age.as_secs() < ICON_CACHE_SECS)
        .unwrap_or(false);

    let bytes = if fresh {
        std::fs::read(&file).map_err(|e| e.to_string())?
    } else {
        let fetched = async {
            let r = http()?.get(&url).timeout(Duration::from_secs(15)).send().await.map_err(|e| e.to_string())?;
            if !r.status().is_success() {
                return Err(format!("http:{}", r.status().as_u16()));
            }
            r.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
        }
        .await;
        match fetched {
            Ok(b) => {
                let _ = std::fs::write(&file, &b);
                b
            }
            Err(e) => std::fs::read(&file).map_err(|_| e)?,
        }
    };

    let lower = path.to_lowercase();
    let mime = if lower.ends_with(".svg") { "image/svg+xml" } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else {
        "image/png"
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ---------------------------------------------------------------- repositórios do utilizador

/// Um repositório do GitHub (separador GITHUB).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct RepoEntry {
    #[serde(default)]
    name: String,
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    homepage: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    forks_count: u64,
    #[serde(default)]
    fork: bool,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    pushed_at: Option<String>,
    #[serde(default)]
    topics: Vec<String>,
    #[serde(default)]
    default_branch: String,
}

#[derive(Serialize)]
struct ReposResult {
    repos: Vec<RepoEntry>,
    offline: bool,
    fetched_at: u64,
}

#[derive(Serialize, Deserialize, Clone)]
struct ReposCache {
    at: u64,
    #[serde(default)]
    etag: Option<String>,
    repos: Vec<RepoEntry>,
}

/// Token do GitHub guardado localmente (opcional, só no build ADMIN). Com token
/// a API mostra também os repositórios privados e o limite sobe para 5000/hora.
fn github_token(app: &AppHandle) -> Option<String> {
    #[cfg(feature = "admin")]
    {
        admin::admin_token(app)
    }
    #[cfg(not(feature = "admin"))]
    {
        let _ = app;
        None
    }
}

/// Lista de repositórios de um utilizador, com cache em disco + ETag
/// (resposta 304 não gasta quota da API). Com token: /user/repos (inclui privados).
#[tauri::command]
async fn get_repos(app: AppHandle, user: String, force: bool) -> Result<ReposResult, String> {
    let user = user.trim().trim_matches('/');
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("baduser".into());
    }
    let dir = data_dir(&app)?.join("repos");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.json", safe_name(user)));
    let cached: Option<ReposCache> =
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());

    if let Some(c) = &cached {
        let age = now().saturating_sub(c.at);
        if age < FORCE_MIN_SECS || (!force && age < REPOS_CACHE_SECS) {
            return Ok(ReposResult { repos: c.repos.clone(), offline: false, fetched_at: c.at });
        }
    }

    let token = github_token(&app);
    let base = if token.is_some() {
        "https://api.github.com/user/repos?per_page=100&sort=pushed".to_string()
    } else {
        format!("https://api.github.com/users/{user}/repos?per_page=100&sort=pushed")
    };
    let mut req = http()?
        .get(&base)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20));
    if let Some(t) = &token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    if let Some(e) = cached.as_ref().and_then(|c| c.etag.as_deref()) {
        req = req.header("If-None-Match", e);
    }
    let r = match req.send().await {
        Ok(r) => r,
        Err(e) => return stale_or_err(&cached, format!("net:{e}")),
    };
    let status = r.status();
    match status.as_u16() {
        304 => {
            let c = cached.clone().ok_or("nocache")?;
            Ok(ReposResult { repos: c.repos, offline: false, fetched_at: now() })
        }
        200 => {
            let etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
            let has_next = r.headers().get("link").and_then(|v| v.to_str().ok())
                .map(|l| l.contains("rel=\"next\"")).unwrap_or(false);
            match r.json::<Vec<RepoEntry>>().await {
                Ok(mut repos) => {
                    // Paginação: até 3 páginas de 100 (chega para contas grandes).
                    if has_next && repos.len() == 100 {
                        for page in 2..=3u32 {
                            let url = format!("{base}&page={page}");
                            let mut req = http()?
                                .get(&url)
                                .header("Accept", "application/vnd.github+json")
                                .timeout(Duration::from_secs(20));
                            if let Some(t) = &token {
                                req = req.header("Authorization", format!("Bearer {t}"));
                            }
                            let Ok(resp) = req.send().await else { break };
                            if !resp.status().is_success() {
                                break;
                            }
                            let Ok(more) = resp.json::<Vec<RepoEntry>>().await else { break };
                            let len = more.len();
                            repos.extend(more);
                            if len < 100 {
                                break;
                            }
                        }
                    }
                    repos.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at));
                    repos.dedup_by(|a, b| a.full_name == b.full_name);
                    let _ = std::fs::write(&file, serde_json::to_string(&ReposCache { at: now(), etag, repos: repos.clone() }).unwrap_or_default());
                    Ok(ReposResult { repos, offline: false, fetched_at: now() })
                }
                Err(e) => stale_or_err(&cached, format!("json:{e}")),
            }
        }
        401 if token.is_some() => stale_or_err(&cached, "http:401".into()),
        403 | 429 => stale_or_err(&cached, "ratelimit".into()),
        c => stale_or_err(&cached, format!("http:{c}")),
    }
}

fn stale_or_err(cached: &Option<ReposCache>, err: String) -> Result<ReposResult, String> {
    match cached {
        Some(c) => Ok(ReposResult { repos: c.repos.clone(), offline: true, fetched_at: c.at }),
        None => Err(err),
    }
}

// ---------------------------------------------------------------- release automática

/// Escolhe o instalador de uma release sem entrada no catálogo: prefere
/// .exe com "setup"/"install", depois .exe normal, depois .msi. Ignora
/// hashes, yml, zip, dmg, apk, builds de outras plataformas e portables.
fn pick_installer_asset(names: &[String]) -> Option<String> {
    let mut best: Option<(i64, String)> = None;
    for n in names {
        let l = n.to_lowercase();
        if [
            ".sha256", ".sig", ".blockmap", ".yml", ".yaml", ".json", ".tgz", ".zip", ".dmg",
            ".apk", ".deb", ".rpm", ".appimage", ".tar.gz", ".7z",
        ]
        .iter()
        .any(|e| l.ends_with(e))
        {
            continue;
        }
        if l.contains("arm") || l.contains("aarch") || l.contains("linux")
            || l.contains("darwin") || l.contains("macos") || l.contains("-mac")
            || l.contains("portable")
        {
            continue;
        }
        let mut s: i64 = 0;
        if l.ends_with(".exe") {
            s += 100;
        } else if l.ends_with(".msi") {
            s += 60;
        } else {
            continue;
        }
        if l.contains("setup") || l.contains("install") {
            s += 30;
        }
        if l.contains("x64") || l.contains("win64") || l.contains("windows") {
            s += 10;
        }
        if l.contains("x86") || l.contains("win32") || l.contains("ia32") {
            s -= 5;
        }
        if best.as_ref().map(|(bs, _)| s > *bs).unwrap_or(true) {
            best = Some((s, n.clone()));
        }
    }
    best.map(|(_, n)| n)
}

/// Repositório original de um fork (None se não for fork). API primeiro
/// (com token, se existir); sem resultado, lê o HTML da página do repo.
async fn repo_parent(app: &AppHandle, repo: &str) -> Option<String> {
    let Ok(dir) = data_dir(app) else { return None };
    let parent_dir = dir.join("parents");
    let _ = std::fs::create_dir_all(&parent_dir);
    let file = parent_dir.join(format!("{}.json", safe_name(repo)));
    if let Ok(t) = std::fs::read_to_string(&file) {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            if now().saturating_sub(v["at"].as_u64().unwrap_or(0)) < 7 * ICON_CACHE_SECS {
                return v["parent"].as_str().map(String::from);
            }
        }
    }

    let mut parent: Option<String> = None;
    let token = github_token(app);
    let api_url = format!("https://api.github.com/repos/{repo}");
    let mut req = match http() {
        Ok(c) => c.get(&api_url).header("Accept", "application/vnd.github+json").timeout(Duration::from_secs(15)),
        Err(_) => return None,
    };
    if let Some(t) = &token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    if let Ok(r) = req.send().await {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                parent = v["parent"]["full_name"].as_str().map(String::from);
            }
        }
    }
    if parent.is_none() {
        // Fallback sem quota: página do repo (link "forked from").
        if let Ok(c) = http() {
            if let Ok(r) = c
                .get(format!("https://github.com/{repo}"))
                .timeout(Duration::from_secs(15))
                .send()
                .await
            {
                if r.status().is_success() {
                    if let Ok(html) = r.text().await {
                        let re = Regex::new(r##"(?s)forked from.{0,300}?href="/([^"#/]+/[^"#/]+)""##).expect("regex");
                        parent = re.captures(&html).map(|c| c[1].to_string());
                    }
                }
            }
        }
    }
    let _ = std::fs::write(&file, json!({ "at": now(), "parent": parent }).to_string());
    parent
}

/// Última release de um repositório SEM entrada no catálogo: resolve o pai
/// (forks usam as releases do original) e escolhe o instalador automaticamente.
#[tauri::command]
async fn get_release_auto(app: AppHandle, repo: String, force: bool) -> Result<ReleaseInfo, String> {
    let parent = repo_parent(&app, &repo).await;
    let eff = parent.as_deref().unwrap_or(&repo);

    let dir = data_dir(&app)?.join("releases");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.auto.json", safe_name(&repo)));
    let cached: Option<ReleaseInfo> =
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached {
        let age = now().saturating_sub(c.checked_at);
        if age < FORCE_MIN_SECS || (!force && age < RELEASE_CACHE_SECS) {
            return Ok(c.clone());
        }
    }
    let save = |info: &ReleaseInfo| {
        let _ = std::fs::write(&file, serde_json::to_string(info).unwrap_or_default());
    };

    // 1) API do GitHub com ETag.
    let api_err = match api_release(eff, cached.as_ref().and_then(|c| c.etag.as_deref())).await {
        ApiAnswer::NotModified if cached.is_some() => {
            let mut c = cached.clone().expect("cache");
            c.checked_at = now();
            c.stale = false;
            save(&c);
            return Ok(c);
        }
        ApiAnswer::Body(v, etag) => {
            let assets = v["assets"].as_array().cloned().unwrap_or_default();
            let names: Vec<String> = assets.iter().filter_map(|a| a["name"].as_str().map(String::from)).collect();
            match pick_installer_asset(&names) {
                Some(asset_name) => {
                    let tag = v["tag_name"].as_str().unwrap_or_default().to_string();
                    let asset = assets.iter().find(|a| a["name"].as_str() == Some(asset_name.as_str()));
                    let info = ReleaseInfo {
                        version: tag.trim_start_matches(['v', 'V']).to_string(),
                        tag,
                        published_at: v["published_at"].as_str().unwrap_or_default().to_string(),
                        notes: v["body"].as_str().unwrap_or_default().to_string(),
                        html_url: v["html_url"].as_str().unwrap_or_default().to_string(),
                        asset_name: asset.and_then(|a| a["name"].as_str()).map(String::from),
                        asset_url: asset.and_then(|a| a["browser_download_url"].as_str()).map(String::from),
                        asset_size: asset.and_then(|a| a["size"].as_u64()).unwrap_or(0),
                        checked_at: now(),
                        stale: false,
                        etag,
                        pattern: "auto".into(),
                    };
                    save(&info);
                    return Ok(info);
                }
                None => "noasset".into(),
            }
        }
        ApiAnswer::NotFound => {
            let _ = std::fs::remove_file(&file);
            return Err("http:404".into());
        }
        ApiAnswer::NotModified => "http:304".into(),
        ApiAnswer::Unavailable(e) => e,
    };

    // 2) Páginas do github.com (sem quota).
    let tag = match pages_latest_tag(eff).await {
        Ok(Some(t)) => t,
        Ok(None) => return Err("http:404".into()),
        Err(_) => {
            return match cached {
                Some(mut c) => {
                    c.stale = true;
                    Ok(c)
                }
                None => Err(api_err),
            }
        }
    };
    if let Some(c) = cached.filter(|c| c.tag == tag && c.pattern == "auto" && c.asset_url.is_some()) {
        let mut c = c;
        c.checked_at = now();
        c.stale = false;
        save(&c);
        return Ok(c);
    }
    let html = http()?
        .get(format!("https://github.com/{eff}/releases/expanded_assets/{tag}"))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("net:{e}"))?
        .text()
        .await
        .map_err(|e| format!("net:{e}"))?;
    let names = asset_names_from_html(&html, eff, &tag);
    let name = pick_installer_asset(&names).ok_or("noasset")?;
    let info = ReleaseInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        html_url: format!("https://github.com/{eff}/releases/tag/{tag}"),
        asset_url: Some(format!("https://github.com/{eff}/releases/download/{tag}/{name}")),
        asset_name: Some(name),
        asset_size: 0,
        published_at: String::new(),
        notes: String::new(),
        tag,
        checked_at: now(),
        stale: false,
        etag: None,
        pattern: "auto".into(),
    };
    save(&info);
    Ok(info)
}

// ---------------------------------------------------------------- releases

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct ReleaseInfo {
    version: String,
    tag: String,
    published_at: String,
    notes: String,
    html_url: String,
    asset_name: Option<String>,
    asset_url: Option<String>,
    asset_size: u64,
    checked_at: u64,
    stale: bool,
    /// ETag da API do GitHub: um pedido com If-None-Match que responde 304 não gasta quota.
    #[serde(default)]
    etag: Option<String>,
    /// Padrão do instalador usado nesta resposta (se o catálogo mudar, a cache deixa de servir).
    #[serde(default)]
    pattern: String,
}

fn parse_release(v: &Value, asset_pattern: &str) -> Result<ReleaseInfo, String> {
    let re = Regex::new(asset_pattern).map_err(|e| format!("regex:{e}"))?;
    let tag = v["tag_name"].as_str().ok_or("json:tag_name")?.to_string();
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str().map(|n| re.is_match(n)).unwrap_or(false));
    Ok(ReleaseInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        tag,
        published_at: v["published_at"].as_str().unwrap_or_default().to_string(),
        notes: v["body"].as_str().unwrap_or_default().to_string(),
        html_url: v["html_url"].as_str().unwrap_or_default().to_string(),
        asset_name: asset.and_then(|a| a["name"].as_str()).map(String::from),
        asset_url: asset.and_then(|a| a["browser_download_url"].as_str()).map(String::from),
        asset_size: asset.and_then(|a| a["size"].as_u64()).unwrap_or(0),
        checked_at: now(),
        stale: false,
        etag: None,
        pattern: asset_pattern.to_string(),
    })
}

/// Resultado de um pedido à API com ETag.
enum ApiAnswer {
    Body(Value, Option<String>),
    NotModified,
    NotFound,
    /// Limite de pedidos, bloqueado ou sem resposta: tentar pelas páginas do github.com.
    Unavailable(String),
}

async fn api_release(repo: &str, etag: Option<&str>) -> ApiAnswer {
    let client = match http() {
        Ok(c) => c,
        Err(e) => return ApiAnswer::Unavailable(e),
    };
    let mut req = client
        .get(format!("https://api.github.com/repos/{repo}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20));
    if let Some(e) = etag {
        req = req.header("If-None-Match", e);
    }
    let r = match req.send().await {
        Ok(r) => r,
        Err(e) => return ApiAnswer::Unavailable(format!("net:{e}")),
    };
    match r.status().as_u16() {
        304 => ApiAnswer::NotModified,
        404 => ApiAnswer::NotFound,
        200 => {
            let etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
            match r.json::<Value>().await {
                Ok(v) => ApiAnswer::Body(v, etag),
                Err(e) => ApiAnswer::Unavailable(format!("json:{e}")),
            }
        }
        403 | 429 => ApiAnswer::Unavailable("ratelimit".into()),
        c => ApiAnswer::Unavailable(format!("http:{c}")),
    }
}

/// Tag para onde o github.com/<repo>/releases/latest redireciona (sem gastar quota da API).
/// Ok(None) = o repositório ainda não tem releases.
async fn pages_latest_tag(repo: &str) -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("SmartToolKit/{}", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("net:{e}"))?;
    let r = client
        .get(format!("https://github.com/{repo}/releases/latest"))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("net:{e}"))?;
    if r.status().as_u16() == 404 {
        return Ok(None);
    }
    let loc = r
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("http:{}", r.status().as_u16()))?
        .to_string();
    Ok(tag_from_location(&loc, repo))
}

fn tag_from_location(loc: &str, repo: &str) -> Option<String> {
    let prefix = format!("https://github.com/{}/releases/tag/", repo).to_lowercase();
    if loc.to_lowercase().starts_with(&prefix) {
        let tag = &loc[prefix.len()..];
        (!tag.is_empty()).then(|| tag.to_string())
    } else {
        None
    }
}

/// Nomes dos ficheiros de uma release, lidos da página expanded_assets do github.com.
fn asset_names_from_html(html: &str, repo: &str, tag: &str) -> Vec<String> {
    let re = Regex::new(&format!(
        r#"(?i)href="/{}/releases/download/{}/([^"?#]+)""#,
        regex::escape(repo),
        regex::escape(tag)
    ))
    .expect("regex");
    let mut out: Vec<String> = re.captures_iter(html).map(|c| c[1].replace("%20", " ")).collect();
    out.dedup();
    out
}

async fn pages_release(repo: &str, asset_pattern: &str, cached: Option<&ReleaseInfo>) -> Result<ReleaseInfo, String> {
    let tag = pages_latest_tag(repo).await?.ok_or("http:404")?;
    if let Some(c) = cached.filter(|c| c.tag == tag && c.pattern == asset_pattern && c.asset_url.is_some()) {
        let mut c = c.clone();
        c.checked_at = now();
        c.stale = false;
        return Ok(c);
    }
    let html = http()?
        .get(format!("https://github.com/{repo}/releases/expanded_assets/{tag}"))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("net:{e}"))?
        .text()
        .await
        .map_err(|e| format!("net:{e}"))?;
    let re = Regex::new(asset_pattern).map_err(|e| format!("regex:{e}"))?;
    let name = asset_names_from_html(&html, repo, &tag).into_iter().find(|n| re.is_match(n));
    Ok(ReleaseInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        asset_url: name.as_ref().map(|n| format!("https://github.com/{repo}/releases/download/{tag}/{n}")),
        asset_name: name,
        asset_size: 0,
        published_at: String::new(),
        notes: String::new(),
        tag,
        checked_at: now(),
        stale: false,
        etag: None,
        pattern: asset_pattern.to_string(),
    })
}

#[tauri::command]
async fn get_release(app: AppHandle, repo: String, asset: String, force: bool) -> Result<ReleaseInfo, String> {
    let dir = data_dir(&app)?.join("releases");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.json", safe_name(&repo)));
    let cached: Option<ReleaseInfo> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());

    let cached = cached.filter(|c| c.pattern == asset);
    if let Some(c) = &cached {
        let age = now().saturating_sub(c.checked_at);
        if age < FORCE_MIN_SECS || (!force && age < RELEASE_CACHE_SECS) {
            return Ok(c.clone());
        }
    }
    let save = |info: &ReleaseInfo| {
        let _ = std::fs::write(&file, serde_json::to_string(info).unwrap_or_default());
    };

    // 1) API do GitHub, com ETag (resposta 304 não conta para o limite de 60/hora).
    let api_err = match api_release(&repo, cached.as_ref().and_then(|c| c.etag.as_deref())).await {
        ApiAnswer::NotModified if cached.is_some() => {
            let mut c = cached.clone().expect("cache");
            c.checked_at = now();
            c.stale = false;
            save(&c);
            return Ok(c);
        }
        ApiAnswer::Body(v, etag) => match parse_release(&v, &asset) {
            Ok(mut info) => {
                info.etag = etag;
                save(&info);
                return Ok(info);
            }
            Err(e) => e,
        },
        ApiAnswer::NotFound => {
            // Sem releases publicadas (ou só pré-releases).
            let _ = std::fs::remove_file(&file);
            return Err("http:404".into());
        }
        ApiAnswer::NotModified => "http:304".into(),
        ApiAnswer::Unavailable(e) => e,
    };

    // 2) Páginas do github.com: não gastam quota e funcionam quando a API está bloqueada.
    match pages_release(&repo, &asset, cached.as_ref()).await {
        Ok(info) => {
            save(&info);
            Ok(info)
        }
        Err(e) if e == "http:404" => Err(e),
        Err(_) => match cached {
            Some(mut c) => {
                c.stale = true;
                Ok(c)
            }
            None => Err(api_err),
        },
    }
}

// ---------------------------------------------------------------- o que está instalado

#[derive(Deserialize, Debug, Default, Clone)]
struct Detect {
    #[serde(rename = "registryKey")]
    registry_key: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "altNames", default)]
    alt_names: Vec<String>,
}

#[derive(Deserialize, Debug, Clone)]
struct DetectSpec {
    id: String,
    #[serde(default)]
    detect: Detect,
    exe: Option<String>,
    /// Pastas onde procurar o exe quando o registo não diz onde está (aceita %VARIAVEIS%).
    #[serde(rename = "exeSearch", default)]
    exe_search: Vec<String>,
}

/// Uma entrada de "Programas e Funcionalidades" (chave Uninstall do registo).
#[derive(Deserialize, Debug, Default, Clone)]
struct UninstallEntry {
    #[serde(default)]
    key: String,
    #[serde(default)]
    name: String,
    version: Option<String>,
    location: Option<String>,
    icon: Option<String>,
    uninstall: Option<String>,
    quiet: Option<String>,
}

#[derive(Serialize, Debug)]
struct Installed {
    version: String,
    location: Option<String>,
    exe: Option<String>,
    uninstall: Option<String>,
    quiet: Option<String>,
}

fn find_entry<'a>(spec: &DetectSpec, entries: &'a [UninstallEntry]) -> Option<&'a UninstallEntry> {
    if let Some(k) = &spec.detect.registry_key {
        if let Some(e) = entries.iter().find(|e| e.key.eq_ignore_ascii_case(k)) {
            return Some(e);
        }
    }
    let names: Vec<String> = spec
        .detect
        .display_name
        .iter()
        .chain(spec.detect.alt_names.iter())
        .map(|n| n.to_lowercase())
        .collect();
    names.iter().find_map(|wanted| {
        entries.iter().find(|e| {
            let n = e.name.to_lowercase();
            // "Smart Timer" apanha "Smart Timer Pro 4.1.1" mas não "Smart Timerizer".
            n == *wanted || n.starts_with(&format!("{wanted} "))
        })
    })
}

/// Caminho do executável a partir de "DisplayIcon" (ex.: "C:\...\App.exe,0").
fn exe_from_icon(icon: &str) -> Option<String> {
    let s = icon.trim().trim_matches('"');
    let s = match s.rfind(',') {
        Some(i) if s[i + 1..].trim().parse::<i32>().is_ok() => &s[..i],
        _ => s,
    };
    let s = s.trim().trim_matches('"');
    s.to_lowercase().ends_with(".exe").then(|| s.to_string())
}

fn resolve_exe(spec: &DetectSpec, e: &UninstallEntry) -> Option<String> {
    let clean = |s: &str| s.trim().trim_matches('"').trim().to_string();
    let is_helper = |p: &Path| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        n.starts_with("unins") || n.starts_with("uninstall") || n.contains("msiexec") || n.contains("setup") || n.contains("update")
    };

    // 1) DisplayIcon a apontar diretamente para o exe da app.
    if let Some(from_icon) = e.icon.as_deref().and_then(exe_from_icon) {
        let p = PathBuf::from(&from_icon);
        if !is_helper(&p) && p.exists() {
            return Some(from_icon);
        }
    }

    // 2) Pastas candidatas: InstallLocation, pasta do ícone, pasta do desinstalador
    //    (o electron-builder não grava InstallLocation) e exeSearch.
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(l) = e.location.as_deref().map(clean).filter(|l| !l.is_empty()) {
        dirs.push(PathBuf::from(l));
    }
    if let Some(i) = e.icon.as_deref().map(|i| clean(i.split(',').next().unwrap_or(i))).filter(|i| !i.is_empty()) {
        if let Some(d) = Path::new(&i).parent() {
            dirs.push(d.to_path_buf());
        }
    }
    for u in [&e.quiet, &e.uninstall].into_iter().flatten() {
        let (exe, _) = split_cmdline(u);
        if !exe.to_lowercase().contains("msiexec") {
            if let Some(d) = Path::new(&exe).parent() {
                dirs.push(d.to_path_buf());
            }
        }
    }
    dirs.extend(spec.exe_search.iter().map(|d| PathBuf::from(expand_env(d))));
    dirs.retain(|d| !d.as_os_str().is_empty());
    dirs.dedup();

    // 2a) O exe com o nome do catálogo numa dessas pastas.
    if let Some(exe) = &spec.exe {
        if let Some(p) = dirs.iter().map(|d| d.join(exe)).find(|p| p.exists()) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    // 2b) Senão, o único .exe da pasta que não é desinstalador/atualizador.
    for d in &dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        let exes: Vec<PathBuf> = rd
            .filter_map(|x| x.ok().map(|x| x.path()))
            .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false) && !is_helper(p))
            .collect();
        if exes.len() == 1 {
            return Some(exes[0].to_string_lossy().into_owned());
        }
    }
    None
}

/// Troca %VARIAVEL% pelo valor da variável de ambiente.
fn expand_env(s: &str) -> String {
    let re = Regex::new(r"%([A-Za-z0-9_()]+)%").expect("regex");
    re.replace_all(s, |c: &regex::Captures| std::env::var(&c[1]).unwrap_or_else(|_| c[0].to_string())).into_owned()
}

fn msiexec() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\msiexec.exe")
}

/// Código de produto MSI ({GUID}) dentro de "MsiExec.exe /X{...}".
fn msi_product_code(s: &str) -> Option<String> {
    let re = Regex::new(r"\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}").expect("regex");
    re.find(s).map(|m| m.as_str().to_string())
}

/// Lista as entradas Uninstall (utilizador + máquina, 64 e 32 bits) via PowerShell.
fn read_uninstall_entries() -> Result<Vec<UninstallEntry>, String> {
    if !cfg!(windows) {
        return Ok(vec![]);
    }
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$paths = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
         'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
         'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
$r = foreach ($p in $paths) {
  Get-ItemProperty $p | Where-Object { $_.DisplayName } | ForEach-Object {
    [pscustomobject]@{
      key = [string]$_.PSChildName; name = [string]$_.DisplayName; version = [string]$_.DisplayVersion
      location = [string]$_.InstallLocation; icon = [string]$_.DisplayIcon
      uninstall = [string]$_.UninstallString; quiet = [string]$_.QuietUninstallString
    }
  }
}
ConvertTo-Json -InputObject @($r) -Compress
"#;
    let out = ps_command(script).output().map_err(|e| format!("ps:{e}"))?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let txt = txt.trim().trim_start_matches('\u{feff}');
    if txt.is_empty() {
        return Ok(vec![]);
    }
    serde_json::from_str(txt).map_err(|e| format!("json:{e}"))
}

#[tauri::command]
async fn get_installed(specs: Vec<DetectSpec>) -> Result<HashMap<String, Installed>, String> {
    let entries = tokio::task::spawn_blocking(read_uninstall_entries)
        .await
        .map_err(|e| e.to_string())??;
    let mut map = HashMap::new();
    for spec in &specs {
        if let Some(e) = find_entry(spec, &entries) {
            let blank = |s: &Option<String>| s.clone().filter(|v| !v.trim().is_empty());
            map.insert(
                spec.id.clone(),
                Installed {
                    version: e.version.clone().unwrap_or_default(),
                    location: blank(&e.location),
                    exe: resolve_exe(spec, e),
                    uninstall: blank(&e.uninstall),
                    quiet: blank(&e.quiet),
                },
            );
        }
    }
    Ok(map)
}

/// Todas as specs do catálogo (apps próprias + groups[].apps).
fn catalog_specs(catalog: &Value) -> Vec<DetectSpec> {
    let mut list: Vec<Value> = catalog["apps"].as_array().cloned().unwrap_or_default();
    for g in catalog["groups"].as_array().into_iter().flatten() {
        list.extend(g["apps"].as_array().cloned().unwrap_or_default());
    }
    list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

fn diagnose(catalog_path: &str, launch: bool) -> Result<Value, String> {
    let catalog: Value = serde_json::from_str(&std::fs::read_to_string(catalog_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let entries = read_uninstall_entries()?;
    let mut apps = serde_json::Map::new();
    for spec in catalog_specs(&catalog) {
        let v = match find_entry(&spec, &entries) {
            Some(e) => {
                let exe = resolve_exe(&spec, e);
                json!({
                    "registry": { "key": e.key, "name": e.name, "version": e.version, "location": e.location,
                                  "icon": e.icon, "uninstall": e.uninstall, "quiet": e.quiet },
                    "exe": exe,
                    "exe_exists": exe.as_deref().map(|p| Path::new(p).exists()),
                    "launch": if launch { exe.as_deref().map(|p| json!(launch_exe(p).map(|_| "ok"))) } else { None },
                })
            }
            None => json!(null),
        };
        apps.insert(spec.id.clone(), v);
    }
    let related: Vec<Value> = entries
        .iter()
        .filter(|e| {
            let n = e.name.to_lowercase();
            ["smart", "playout", "timer", "jingle", "led", "sim", "cg", "multics", "oscam", "resolume", "card"]
                .iter()
                .any(|k| n.contains(k))
        })
        .map(|e| json!({ "key": e.key, "name": e.name, "location": e.location, "icon": e.icon }))
        .collect();
    Ok(json!({ "entries_total": entries.len(), "apps": apps, "related_entries": related }))
}

// ---------------------------------------------------------------- processos

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn ps_command(script: &str) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Script que corre um programa (com UAC se o instalador o pedir), espera e devolve o código de saída.
/// Usa WaitForExit() e não "Start-Process -Wait": o -Wait espera também pelos processos filhos, e
/// alguns instaladores reabrem a app no fim de uma atualização silenciosa — o Smart Tool-Kit
/// ficaria em "A instalar…" até a app ser fechada.
/// 1223 = o utilizador recusou o pedido de administrador.
fn start_process_script(exe: &str, args: &[String]) -> String {
    let args: Vec<String> = args.iter().filter(|a| !a.trim().is_empty()).map(|a| ps_quote(a)).collect();
    let arglist = if args.is_empty() { String::new() } else { format!(" -ArgumentList {}", args.join(",")) };
    format!(
        "$ErrorActionPreference='Stop'; try {{ $p = Start-Process -FilePath {}{} -PassThru; $null = $p.Handle; $p.WaitForExit(); exit $p.ExitCode }} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1223 }}",
        ps_quote(exe),
        arglist
    )
}

async fn run_and_wait(exe: String, args: Vec<String>) -> Result<(), String> {
    let script = start_process_script(&exe, &args);
    let code = tokio::task::spawn_blocking(move || ps_command(&script).output().map(|o| o.status.code().unwrap_or(-1)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("ps:{e}"))?;
    match code {
        0 | 3010 | 1641 => Ok(()),
        1223 | 1602 => Err("cancelled".into()),
        c => Err(format!("exit:{c}")),
    }
}

/// Separa "\"C:\Program Files\X\unins000.exe\" /S" em (exe, resto).
fn split_cmdline(s: &str) -> (String, String) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
        return (rest.to_string(), String::new());
    }
    if let Some(i) = s.to_lowercase().find(".exe") {
        let cut = i + 4;
        return (s[..cut].to_string(), s[cut..].trim().to_string());
    }
    match s.split_once(' ') {
        Some((a, b)) => (a.to_string(), b.trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

// ---------------------------------------------------------------- download

#[derive(Serialize, Clone)]
struct Progress {
    id: String,
    phase: &'static str,
    received: u64,
    total: u64,
}

fn emit(app: &AppHandle, id: &str, phase: &'static str, received: u64, total: u64) {
    let _ = app.emit("smarttoolkit://progress", Progress { id: id.to_string(), phase, received, total });
}

async fn download(app: &AppHandle, id: &str, url: &str, file_name: &str, expected: u64) -> Result<PathBuf, String> {
    if !is_allowed_download(url) {
        return Err("badurl".into());
    }
    let dir = std::env::temp_dir().join("SmartToolKit");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(safe_name(file_name));

    let resp = http()?.get(url).send().await.map_err(|e| format!("net:{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("http:{}", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(expected);
    let mut file = tokio::fs::File::create(&path).await.map_err(|e| e.to_string())?;
    let mut stream = resp.bytes_stream();
    let mut received = 0u64;
    let mut last = Instant::now();
    emit(app, id, "download", 0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("net:{e}"))?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        if last.elapsed() > Duration::from_millis(120) {
            emit(app, id, "download", received, total);
            last = Instant::now();
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    emit(app, id, "download", received, total);

    let want = if expected > 0 { expected } else { total };
    if want > 0 && received != want {
        let _ = std::fs::remove_file(&path);
        return Err("incomplete".into());
    }
    Ok(path)
}

// ---------------------------------------------------------------- ações

/// Só um instalador corre de cada vez (o Windows Installer e o Inno Setup não gostam de dois em
/// simultâneo). Os downloads podem ir em paralelo; quem chega fica "na fila" até ser a sua vez.
static INSTALL_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn install_turn(app: &AppHandle, id: &str) -> tokio::sync::MutexGuard<'static, ()> {
    match INSTALL_LOCK.try_lock() {
        Ok(g) => g,
        Err(_) => {
            emit(app, id, "queued", 0, 0);
            INSTALL_LOCK.lock().await
        }
    }
}

#[tauri::command]
async fn install_app(
    app: AppHandle,
    id: String,
    url: String,
    file_name: String,
    size: u64,
    silent_args: Vec<String>,
) -> Result<(), String> {
    let path = download(&app, &id, &url, &file_name, size).await?;
    let _turn = install_turn(&app, &id).await;
    emit(&app, &id, "install", 0, 0);
    let file = path.to_string_lossy().into_owned();
    let result = if file.to_lowercase().ends_with(".msi") {
        // /passive mostra só a barra de progresso e pede administrador se o pacote precisar.
        let mut args = vec!["/i".to_string(), format!("\"{file}\""), "/passive".into(), "/norestart".into()];
        args.extend(silent_args);
        run_and_wait(msiexec(), args).await
    } else {
        run_and_wait(file, silent_args).await
    };
    let _ = std::fs::remove_file(&path);
    emit(&app, &id, "done", 0, 0);
    result
}

#[tauri::command]
async fn uninstall_app(
    app: AppHandle,
    id: String,
    uninstall: Option<String>,
    quiet: Option<String>,
    args: Vec<String>,
) -> Result<(), String> {
    let (exe, rest, extra) = match (quiet.filter(|q| !q.trim().is_empty()), uninstall) {
        (Some(q), _) => {
            let (e, r) = split_cmdline(&q);
            (e, r, vec![])
        }
        (None, Some(u)) => {
            let (e, r) = split_cmdline(&u);
            (e, r, args)
        }
        (None, None) => return Err("nouninstall".into()),
    };
    let _turn = install_turn(&app, &id).await;
    if exe.to_lowercase().contains("msiexec") {
        let code = msi_product_code(&rest).ok_or("nouninstall")?;
        emit(&app, &id, "uninstall", 0, 0);
        let r = run_and_wait(msiexec(), vec!["/x".into(), code, "/passive".into(), "/norestart".into()]).await;
        emit(&app, &id, "done", 0, 0);
        return r;
    }
    let mut all = vec![rest];
    all.extend(extra);
    emit(&app, &id, "uninstall", 0, 0);
    let r = run_and_wait(exe, all).await;
    emit(&app, &id, "done", 0, 0);
    r
}

#[tauri::command]
fn launch_app(path: String) -> Result<(), String> {
    launch_exe(&path)
}

fn launch_exe(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(format!("notfound:{path}"));
    }
    let mut cmd = Command::new(p);
    if let Some(dir) = p.parent() {
        cmd.current_dir(dir);
    }
    match cmd.spawn() {
        Ok(_) => Ok(()),
        Err(e) if e.raw_os_error() == Some(740) => {
            let script = format!("Start-Process -FilePath {}", ps_quote(path));
            ps_command(&script).spawn().map(|_| ()).map_err(|e| format!("ps:{e}"))
        }
        Err(e) => Err(format!("launch:{e}")),
    }
}

#[tauri::command]
fn open_folder(app: AppHandle, path: String) -> Result<(), String> {
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("badurl".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    windows: bool,
    /// true no build ADMIN (o Hub distribuído não tem esta funcionalidade).
    admin: bool,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        windows: cfg!(windows),
        admin: cfg!(feature = "admin"),
    }
}

/// Atualiza o próprio Smart Tool-Kit: descarrega o instalador novo, fecha-se, instala e volta a abrir.
#[tauri::command]
async fn self_update(app: AppHandle, url: String, file_name: String, size: u64, silent_args: Vec<String>) -> Result<(), String> {
    let path = download(&app, "smarttoolkit", &url, &file_name, size).await?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let args: Vec<String> = silent_args.iter().map(|a| ps_quote(a)).collect();
    let arglist = if args.is_empty() { String::new() } else { format!(" -ArgumentList {}", args.join(",")) };
    let script = format!(
        "Start-Sleep -Seconds 2; $p = Start-Process -FilePath {}{} -PassThru; $p.WaitForExit(); Remove-Item -LiteralPath {} -ErrorAction SilentlyContinue; Start-Process -FilePath {}",
        ps_quote(&path.to_string_lossy()),
        arglist,
        ps_quote(&path.to_string_lossy()),
        ps_quote(&me.to_string_lossy())
    );
    ps_command(&script).spawn().map_err(|e| format!("ps:{e}"))?;
    emit(&app, "smarttoolkit", "install", 0, 0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------- screenshots

/// Extrai URLs de imagens de um README (markdown `![alt](url)`, reference-style e `<img src>`).
fn readme_images(md: &str, repo: &str, branch: &str) -> Vec<String> {
    // Definições reference-style: [id]: url
    let defs_re = Regex::new(r##"(?m)^\s*\[([^\]]+)\]:\s*(?:<([^>]+)>|(\S+))\s*(?:"[^"]*")?\s*$"##).expect("regex");
    let mut defs: HashMap<String, String> = HashMap::new();
    for cap in defs_re.captures_iter(md) {
        let url = cap.get(2).map(|m| m.as_str()).or_else(|| cap.get(3).map(|m| m.as_str())).unwrap_or("");
        defs.insert(cap[1].to_lowercase(), url.to_string());
    }
    let md_re = Regex::new(r"!\[[^\]]*\]\(([^)\s]+)[^)]*\)").expect("regex");
    let mdref_re = Regex::new(r"!\[[^\]]*\]\[([^\]]+)\]").expect("regex");
    // Aceita src com ou sem aspas.
    let html_re = Regex::new(r##"(?i)<img[^>]+src\s*=\s*["']?([^"'\s>]+)"##).expect("regex");
    let mut urls: Vec<String> = Vec::new();
    for cap in md_re.captures_iter(md) {
        if let Some(u) = resolve_readme_img(cap.get(1).map(|m| m.as_str()).unwrap_or(""), repo, branch) {
            urls.push(u);
        }
    }
    for cap in mdref_re.captures_iter(md) {
        if let Some(u) = defs.get(&cap[1].to_lowercase()) {
            if let Some(r) = resolve_readme_img(u, repo, branch) {
                urls.push(r);
            }
        }
    }
    for cap in html_re.captures_iter(md) {
        if let Some(u) = resolve_readme_img(cap.get(1).map(|m| m.as_str()).unwrap_or(""), repo, branch) {
            urls.push(u);
        }
    }
    urls.dedup();
    urls.truncate(24);
    urls
}

/// Resolve o caminho de uma imagem do README para um URL raw do GitHub.
/// Ignora badges, escudos, avatares e SVGs.
fn resolve_readme_img(url: &str, repo: &str, branch: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() || u.starts_with('#') {
        return None;
    }
    if u.starts_with("http://") || u.starts_with("https://") {
        let lower = u.to_lowercase();
        let bad = [
            "shield.io", "badge", "coveralls", "codecov", "buymeacoffee", "paypal", "ko-fi",
            "patreon", "avatars.githubusercontent", "travis-ci", "appveyor", "github.com/assets",
            "img.shields", "deps.dev", "snyk.io", "github-readme-stats",
        ];
        if lower.ends_with(".svg") || bad.iter().any(|b| lower.contains(b)) {
            return None;
        }
        return Some(u.to_string());
    }
    if u.starts_with("//") {
        return None;
    }
    let path = if u.starts_with('/') { &u[1..] } else { u };
    let path = path.split('#').next().unwrap_or(path).to_string();
    if path.to_lowercase().ends_with(".svg") || path.is_empty() {
        return None;
    }
    Some(format!("https://raw.githubusercontent.com/{repo}/{branch}/{path}"))
}

#[derive(Serialize, Deserialize)]
struct ShotsCache {
    at: u64,
    urls: Vec<String>,
}

/// Screenshots de um repositório, tiradas do README (cache 1 dia).
#[tauri::command]
async fn get_screenshots(app: AppHandle, repo: String, branch: String) -> Result<Vec<String>, String> {
    let dir = data_dir(&app)?.join("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // A versão da app no nome invalida a cache a cada atualização.
    let file = dir.join(format!("{}_{}_v{}.json", safe_name(&repo), safe_name(&branch), env!("CARGO_PKG_VERSION")));
    let cached: Option<ShotsCache> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached {
        if now().saturating_sub(c.at) < ICON_CACHE_SECS {
            return Ok(c.urls.clone());
        }
    }

    // Tentar os nomes habituais do README (raw.githubusercontent é sensível a maiúsculas).
    // Com token, lê também READMEs de repositórios privados.
    let token = github_token(&app);
    let mut md: Option<String> = None;
    for name in ["README.md", "readme.md", "Readme.md", "README.MD", "README.markdown", "README"] {
        let url = format!("https://raw.githubusercontent.com/{repo}/{branch}/{name}");
        let mut req = match http() {
            Ok(c) => c.get(&url).timeout(Duration::from_secs(15)),
            Err(_) => continue,
        };
        if let Some(t) = &token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let r = match req.send().await {
            Ok(r) => r,
            Err(_) => continue,
        };
        if r.status().is_success() {
            md = r.text().await.ok();
            break;
        }
    }
    let urls = md.map(|m| readme_images(&m, &repo, &branch)).unwrap_or_default();

    // Repositórios privados: o webview não consegue autenticar-se, por isso as
    // imagens são convertidas em data URLs pelo backend (com o token).
    let private = if let Some(t) = &token {
        let mut req = http()?.get(&format!("https://api.github.com/repos/{repo}"));
        req = req.header("Authorization", format!("Bearer {t}"));
        match req.send().await {
            Ok(r) if r.status().is_success() => r
                .json::<Value>()
                .await
                .ok()
                .map(|v| v["private"].as_bool().unwrap_or(false))
                .unwrap_or(false),
            _ => false,
        }
    } else {
        false
    };
    let final_urls = if private && token.is_some() {
        let mut out: Vec<String> = Vec::new();
        for u in urls {
            if let Some(data) = fetch_as_data_url(&u, token.as_deref()).await {
                out.push(data);
            }
        }
        out
    } else {
        urls
    };

    let _ = std::fs::write(&file, serde_json::to_string(&ShotsCache { at: now(), urls: final_urls.clone() }).unwrap_or_default());
    Ok(final_urls)
}

/// Descarrega uma imagem (com token se existir) e devolve-a como data URL.
async fn fetch_as_data_url(url: &str, token: Option<&str>) -> Option<String> {
    let mut req = match http() {
        Ok(c) => c.get(url).timeout(Duration::from_secs(20)),
        Err(_) => return None,
    };
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let r = req.send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let bytes = r.bytes().await.ok()?;
    if bytes.is_empty() {
        return None;
    }
    let lower = url.to_lowercase();
    let mime = if lower.ends_with(".svg") { "image/svg+xml" } else if lower.ends_with(".gif") { "image/gif" }
        else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" } else { "image/png" };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ---------------------------------------------------------------- ícone de um repositório

/// Candidatos tentados quando a API das árvores não está disponível (sem gastar quota).
// Ordem = preferencia: o loop devolve o PRIMEIRO que existir, por isso os
// icones quadrados vem todos ANTES dos logos (wordmark), que ficam no fim.
const ICON_CANDIDATES: &[&str] = &[
    // raiz - icones quadrados
    "icon.png", "icon.svg", "app-icon.png", "app_icon.png", "appicon.png",
    "app-icon.svg", "app_icon.svg",
    // pastas comuns - icones quadrados
    "assets/icon.png", "assets/app_icon.png", "assets/app-icon.png", "assets/icon.svg",
    "build/icon.png", "src-tauri/icons/icon.png", "public/icon.png", "web/icon.png",
    "images/icon.png", "resources/icon.png", "assets/images/icon.png",
    "icon.jpg",
    // logos (wordmark) - so usados se nao houver nenhum icone acima
    "logo.png", "logo.svg", "logo.jpg", "assets/logo.png", "assets/logo.svg",
    "public/logo.png", "img/logo.png", "images/logo.png", "static/img/logo.png",
    "resources/logo.png",
];

/// Escolhe o melhor ícone da árvore do repo: prefere "icon", depois "logo",
/// em pastas conhecidas e perto da raiz. Ignora screenshots, docs, favicons, etc.
fn pick_repo_icon(paths: &[String]) -> Option<String> {
    let mut best: Option<(i64, String)> = None;
    for path in paths {
        let p = path.to_lowercase();
        let bad = ["screenshot", "screen", "docs", "example", "test", ".github", "node_modules",
            "dist", "favicon", "tray", "storelogo", "square", "icon.ico"];
        if bad.iter().any(|b| p.contains(b)) {
            continue;
        }
        let file = p.rsplit('/').next().unwrap_or(&p).to_string();
        let dir = p.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        let mut s: i64 = match file.as_str() {
            "icon.png" => 120,
            "icon.svg" => 115,
            "app-icon.svg" | "app_icon.svg" => 110,
            "app-icon.png" | "app_icon.png" => 108,
            "appicon.png" | "appicon.svg" => 100,
            "logo.png" => 90,
            "logo.svg" => 85,
            _ => {
                let is_img = file.ends_with(".png") || file.ends_with(".svg")
                    || file.ends_with(".jpg") || file.ends_with(".jpeg") || file.ends_with(".webp");
                if !is_img {
                    continue;
                }
                if file.contains("icon") { 60 } else if file.contains("logo") { 55 } else { 0 }
            }
        };
        for good in ["assets", "build", "src-tauri/icons", "resources", "public", "images", "app"] {
            if dir.starts_with(good) || dir == good {
                s += 8;
                break;
            }
        }
        if dir.is_empty() {
            s += 15;
        }
        s -= (p.matches('/').count() as i64) * 2;
        if best.as_ref().map(|(bs, _)| s > *bs).unwrap_or(true) {
            best = Some((s, path.clone()));
        }
    }
    best.map(|(_, p)| p)
}

/// Melhor ícone da árvore do repo pela API (com token se existir).
async fn repo_tree_icon(repo: &str, branch: &str, token: Option<&str>) -> Option<String> {
    let tree_url = format!("https://api.github.com/repos/{repo}/git/trees/{branch}?recursive=1");
    let mut req = match http() {
        Ok(c) => c.get(&tree_url).header("Accept", "application/vnd.github+json").timeout(Duration::from_secs(20)),
        Err(_) => return None,
    };
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let r = req.send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let v: Value = r.json().await.ok()?;
    let tree = v["tree"].as_array()?;
    let paths: Vec<String> = tree.iter().filter_map(|n| n["path"].as_str().map(String::from)).collect();
    pick_repo_icon(&paths)
}

#[derive(Serialize, Deserialize)]
struct RepoIconCache {
    at: u64,
    data: Option<String>,
}

/// Ícone real de um repositório (data URL) ou None. Cache de 7 dias.
#[tauri::command]
async fn get_repo_icon(app: AppHandle, repo: String, branch: String) -> Result<Option<String>, String> {
    let dir = data_dir(&app)?.join("repo_icons");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // A versão da app no nome invalida a cache a cada atualização (resultados
    // falhados de versões antigas não ficam agarrados 7 dias).
    let file = dir.join(format!("{}_{}_v{}.json", safe_name(&repo), safe_name(&branch), env!("CARGO_PKG_VERSION")));
    let cached: Option<RepoIconCache> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached {
        if now().saturating_sub(c.at) < 7 * ICON_CACHE_SECS {
            return Ok(c.data.clone());
        }
    }

    // Estratégia para encontrar o ícone (para não esgotar a quota de 60 pedidos/hora
    // da API sem token):
    //  - com token: árvore do repo (autorizada) e depois candidatos;
    //  - sem token: candidatos habituais no raw (sem quota) e só depois a árvore.
    let mut icon_path: Option<String> = None;
    let token = github_token(&app);
    if token.is_some() {
        if let Some(p) = repo_tree_icon(&repo, &branch, token.as_deref()).await {
            icon_path = Some(p);
        }
    }
    if icon_path.is_none() {
        for cand in ICON_CANDIDATES {
            let url = format!("https://raw.githubusercontent.com/{repo}/{branch}/{cand}");
            let mut req = http()?.get(&url).timeout(Duration::from_secs(10));
            if let Some(t) = &token {
                req = req.header("Authorization", format!("Bearer {t}"));
            }
            if let Ok(r) = req.send().await {
                if r.status().is_success() {
                    icon_path = Some(cand.to_string());
                    break;
                }
            }
        }
    }
    if icon_path.is_none() && token.is_none() {
        if let Some(p) = repo_tree_icon(&repo, &branch, None).await {
            icon_path = Some(p);
        }
    }

    let data = match &icon_path {
        Some(p) => {
            let url = if p.starts_with("http") { p.clone() } else {
                format!("https://raw.githubusercontent.com/{repo}/{branch}/{p}")
            };
            let mut req = http()?.get(&url).timeout(Duration::from_secs(15));
            if let Some(t) = &token {
                req = req.header("Authorization", format!("Bearer {t}"));
            }
            match req.send().await {
                Ok(r) if r.status().is_success() => match r.bytes().await {
                    Ok(bytes) if !bytes.is_empty() => {
                        let lower = p.to_lowercase();
                        let mime = if lower.ends_with(".svg") { "image/svg+xml" } else { "image/png" };
                        Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
                    }
                    _ => None,
                },
                _ => None,
            }
        }
        None => None,
    };
    let _ = std::fs::write(&file, serde_json::to_string(&RepoIconCache { at: now(), data: data.clone() }).unwrap_or_default());
    Ok(data)
}

// ---------------------------------------------------------------- arranque

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Diagnóstico sem janela (usado no teste em Windows do GitHub Actions):
    //   SmartToolKit.exe --diagnose <apps.json> <saida.json>
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 4 && args[1] == "--diagnose" {
        let launch = args.iter().any(|a| a == "--launch");
        let out = diagnose(&args[2], launch).unwrap_or_else(|e| json!({ "error": e }));
        let _ = std::fs::write(&args[3], serde_json::to_string_pretty(&out).unwrap_or_default());
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(build_handler())
        .run(tauri::generate_context!())
        .expect("erro ao arrancar o Smart Tool-Kit");
}

/// Comandos registados. O build Hub (sem a feature admin) NÃO inclui os
/// comandos de ADMIN/token/publicar — a funcionalidade nem sequer é compilada.
#[cfg(feature = "admin")]
fn build_handler() -> impl Fn(tauri::ipc::Invoke) -> bool {
    tauri::generate_handler![
        get_catalog,
        get_icon,
        get_repos,
        get_release,
        get_release_auto,
        get_installed,
        install_app,
        uninstall_app,
        launch_app,
        open_folder,
        open_url,
        app_info,
        self_update,
        get_admin,
        set_admin,
        get_screenshots,
        get_repo_icon,
        get_github_token,
        set_github_token,
        publish_catalog
    ]
}

#[cfg(not(feature = "admin"))]
fn build_handler() -> impl Fn(tauri::ipc::Invoke) -> bool {
    tauri::generate_handler![
        get_catalog,
        get_icon,
        get_repos,
        get_release,
        get_release_auto,
        get_installed,
        install_app,
        uninstall_app,
        launch_app,
        open_folder,
        open_url,
        app_info,
        self_update,
        get_screenshots,
        get_repo_icon
    ]
}

// ---------------------------------------------------------------- testes

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, name: &str) -> UninstallEntry {
        UninstallEntry { key: key.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn matches_by_registry_key_then_name() {
        let entries = vec![
            entry("{6B0C4C2E-5A51-4F0B-9E0C-2C7D9A1F5E11}_is1", "SMART JINGLE"),
            entry("abc", "Smart Timerizer Pro"),
            entry("7a1f-guid", "Smart Timer Pro 4.1.1"),
        ];
        let ps = DetectSpec {
            id: "smart-jingle".into(),
            detect: Detect { registry_key: Some("{6b0c4c2e-5a51-4f0b-9e0c-2c7d9a1f5e11}_IS1".into()), display_name: None, alt_names: vec![] },
            exe: None,
            exe_search: vec![],
        };
        assert_eq!(find_entry(&ps, &entries).unwrap().name, "SMART JINGLE");
        let ms = DetectSpec {
            id: "smart-timer-pro".into(),
            detect: Detect { registry_key: None, display_name: Some("Smart Timer Pro".into()), alt_names: vec![] },
            exe: None,
            exe_search: vec![],
        };
        assert_eq!(find_entry(&ms, &entries).unwrap().key, "7a1f-guid");
        let none = DetectSpec { id: "x".into(), detect: Detect::default(), exe: None, exe_search: vec![] };
        assert!(find_entry(&none, &entries).is_none());
    }

    #[test]
    fn exe_from_display_icon() {
        assert_eq!(exe_from_icon(r#""C:\A B\Smart Timer Pro.exe",0"#).as_deref(), Some(r"C:\A B\Smart Timer Pro.exe"));
        assert_eq!(exe_from_icon(r"C:\A\SmartPlayCue.exe").as_deref(), Some(r"C:\A\SmartPlayCue.exe"));
        assert_eq!(exe_from_icon(r"C:\A\app.ico"), None);
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(
            split_cmdline(r#""C:\Program Files\X\unins000.exe""#),
            (r"C:\Program Files\X\unins000.exe".into(), String::new())
        );
        assert_eq!(
            split_cmdline(r#""C:\Users\d\AppData\Local\Programs\smart-timer-pro\Uninstall Smart Timer Pro.exe" /currentuser /S"#),
            (r"C:\Users\d\AppData\Local\Programs\smart-timer-pro\Uninstall Smart Timer Pro.exe".into(), "/currentuser /S".into())
        );
        assert_eq!(
            split_cmdline(r"C:\Program Files\X\unins000.exe /SILENT"),
            (r"C:\Program Files\X\unins000.exe".into(), "/SILENT".into())
        );
    }

    #[test]
    fn quotes_for_powershell() {
        assert_eq!(ps_quote("C:\\Dan's\\a.exe"), "'C:\\Dan''s\\a.exe'");
        let s = start_process_script("C:\\x.exe", &["/S".into(), "".into()]);
        assert!(s.contains("-FilePath 'C:\\x.exe' -ArgumentList '/S' -PassThru"));
        assert!(s.contains("WaitForExit()") && !s.contains("-Wait "));
    }

    #[test]
    fn parses_release_and_picks_asset() {
        let v = json!({
            "tag_name": "v4.1.1", "published_at": "2026-12-01T10:00:00Z", "body": "notas", "html_url": "u",
            "assets": [
                {"name": "Smart-Timer-Pro-Setup-4.1.1.exe.blockmap", "browser_download_url": "a", "size": 1},
                {"name": "Smart-Timer-Pro-Setup-4.1.1.exe", "browser_download_url": "b", "size": 2}
            ]
        });
        let r = parse_release(&v, r"^Smart-Timer-Pro-Setup-.*\.exe$").unwrap();
        assert_eq!(r.version, "4.1.1");
        assert_eq!(r.asset_url.as_deref(), Some("b"));
        let j = json!({"tag_name":"v0.3.14","assets":[
            {"name":"Smart.Jingle-0.3.14-universal.dmg","browser_download_url":"x","size":1},
            {"name":"Smart.Jingle.Setup.0.3.14.exe","browser_download_url":"y","size":9}]});
        assert_eq!(parse_release(&j, r"^Smart\.Jingle\.Setup\..*\.exe$").unwrap().asset_url.as_deref(), Some("y"));
    }

    #[test]
    fn allowed_downloads_only_from_github() {
        assert!(is_allowed_download("https://github.com/sharillas/SmartPlayCue/releases/download/v2.7.0/SmartPlayCue-Setup-2.7.0.exe"));
        assert!(!is_allowed_download("https://evil.example/x.exe"));
        assert!(!is_allowed_download("https://github.com/someoneelse/x/archive/main.zip"));
    }

    #[test]
    fn msi_helpers() {
        assert_eq!(
            msi_product_code("MsiExec.exe /X{1A2B3C4D-1111-2222-3333-444455556666}").as_deref(),
            Some("{1A2B3C4D-1111-2222-3333-444455556666}")
        );
        assert_eq!(msi_product_code("C:\\x\\unins000.exe"), None);
        std::env::set_var("SMARTTOOLKIT_TEST_DIR", "/tmp/stk");
        assert_eq!(expand_env("%SMARTTOOLKIT_TEST_DIR%\\Smart"), "/tmp/stk\\Smart");
        assert_eq!(expand_env("%NAO_EXISTE_XYZ%\\a"), "%NAO_EXISTE_XYZ%\\a");
        let re = Regex::new(r"^Smart-Led-Calc_.*_x64-setup\.exe$").unwrap();
        assert!(re.is_match("Smart-Led-Calc_1.4.1_x64-setup.exe"));
        assert!(!re.is_match("Smart-Led-Calc_1.4.1_x64_en-US.msi"));
    }

    #[test]
    fn matches_alt_names() {
        let entries = vec![entry("{G}", "SmartChoice LED Calculator")];
        let spec = DetectSpec {
            id: "smart-led-calc".into(),
            detect: Detect { registry_key: None, display_name: Some("Smart Led Calc".into()), alt_names: vec!["SmartChoice LED Calculator".into()] },
            exe: None,
            exe_search: vec![],
        };
        assert_eq!(find_entry(&spec, &entries).unwrap().key, "{G}");
    }

    #[test]
    fn pages_parsing() {
        assert_eq!(
            tag_from_location("https://github.com/sharillas/SmartPlayCue/releases/tag/v2.7.0", "sharillas/SmartPlayCue").as_deref(),
            Some("v2.7.0")
        );
        assert_eq!(tag_from_location("https://github.com/sharillas/SmartPlayCue/releases", "sharillas/SmartPlayCue"), None);
        assert_eq!(tag_from_location("https://login.example/portal", "sharillas/SmartPlayCue"), None);
        let html = r#"<a href="/sharillas/SmartPlayCue/releases/download/v2.7.0/SmartPlayCue-Setup-2.7.0.exe" rel="nofollow">
            <a href="/sharillas/SmartPlayCue/releases/download/v2.7.0/SHA256SUMS.txt">
            <a href="/sharillas/SmartPlayCue/archive/refs/tags/v2.7.0.zip">"#;
        let names = asset_names_from_html(html, "sharillas/SmartPlayCue", "v2.7.0");
        assert_eq!(names, vec!["SmartPlayCue-Setup-2.7.0.exe", "SHA256SUMS.txt"]);
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("sharillas/SmartPlayCue"), "sharillas_SmartPlayCue");
        assert_eq!(safe_name(".."), "file");
    }

    #[test]
    fn readme_images_and_resolution() {
        let md = r#"
![screenshot](docs/shot1.png)
<img src="https://user-images.com/x/y.png" width="300">
![](/assets/print.jpg#gh-light-mode-only)
![badge](https://img.shields.io/badge/x-y.svg)
![logo](logo.svg)
"#;
        let urls = readme_images(md, "sharillas/Smart-Timer-Pro", "master");
        assert_eq!(urls.len(), 3);
        assert!(urls[0].ends_with("docs/shot1.png"));
        assert!(urls[1].ends_with("assets/print.jpg"));
        assert_eq!(urls[2], "https://user-images.com/x/y.png");
        assert!(resolve_readme_img("https://img.shields.io/badge/x-y.svg", "r", "b").is_none());
        assert!(resolve_readme_img("logo.svg", "r", "b").is_none());
        assert_eq!(
            resolve_readme_img("docs/a.png", "r/b", "main").as_deref(),
            Some("https://raw.githubusercontent.com/r/b/main/docs/a.png")
        );
        // Reference-style + <img src> sem aspas.
        let md2 = "![ref][img1]\n\n<img width=10 src=https://x.com/a.png>\n\n[img1]: ./docs/ref.png";
        let urls2 = readme_images(md2, "r/b", "main");
        assert_eq!(urls2.len(), 2);
        assert!(urls2[0].ends_with("docs/ref.png"));
        assert_eq!(urls2[1], "https://x.com/a.png");
    }

    #[test]
    fn picks_best_installer_asset() {
        let names: Vec<String> = vec![
            "SmartEncoder-Setup-2.4.0.exe.sha256".into(),
            "SmartEncoder-Setup-2.4.0.exe".into(),
            "SmartEncoder-2.4.0.dmg".into(),
            "SmartEncoder-2.4.0-arm64.AppImage".into(),
            "SmartEncoder-Portable.exe".into(),
        ];
        assert_eq!(pick_installer_asset(&names).as_deref(), Some("SmartEncoder-Setup-2.4.0.exe"));
        let names2: Vec<String> = vec![
            "latest.yml".into(),
            "App-1.0.0.dmg".into(),
            "App-1.0.0.zip".into(),
            "App-1.0.0.exe".into(),
        ];
        assert_eq!(pick_installer_asset(&names2).as_deref(), Some("App-1.0.0.exe"));
        let names3: Vec<String> = vec!["x-linux.tar.gz".into(), "x.dmg".into()];
        assert_eq!(pick_installer_asset(&names3), None);
    }

    #[test]
    fn picks_best_repo_icon() {
        let paths: Vec<String> = vec![
            "src/StagePlayout.App/Assets/logo.png",
            "src/StagePlayout.App/Assets/app-icon.svg",
            "docs/screenshots/shot.png",
            "favicon.ico",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(pick_repo_icon(&paths).as_deref(), Some("src/StagePlayout.App/Assets/app-icon.svg"));
        let p2: Vec<String> = vec![
            "assets/logo.png".into(),
            "assets/icon.png".into(),
        ];
        assert_eq!(pick_repo_icon(&p2).as_deref(), Some("assets/icon.png"));
        let p3: Vec<String> = vec!["a/b/c/logo.png".into(), "logo.png".into()];
        assert_eq!(pick_repo_icon(&p3).as_deref(), Some("logo.png"));
        let p4: Vec<String> = vec!["docs/x.png".into()];
        assert_eq!(pick_repo_icon(&p4), None);
    }
}
