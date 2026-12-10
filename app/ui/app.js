// Smart Tool-Kit — interface. Fala com o backend Rust através de invoke() do Tauri.
// Aberto num browser normal (sem Tauri) usa dados simulados, só para pré-visualizar.
(() => {
  'use strict';

  const TAURI = window.__TAURI__;
  const IS_TAURI = !!(TAURI && TAURI.core);
  const $ = (s, el = document) => el.querySelector(s);
  const $$ = (s, el = document) => [...el.querySelectorAll(s)];

  // ------------------------------------------------------------ simulação (pré-visualização no browser)
  const mockListeners = [];
  const mockInstalled = {};
  const mock = {
    async get_catalog() {
      const r = await fetch('/apps.json', { cache: 'no-store' });
      return { catalog: await r.json(), offline: false, fetched_at: Date.now() / 1000 };
    },
    async get_icon({ path }) { return path.startsWith('http') ? path : '/' + path; },
    async get_repos({ user }) {
      const r = await fetch('/sharillas-repos.json', { cache: 'no-store' });
      return { repos: await r.json(), offline: false, fetched_at: Date.now() / 1000 };
    },
    async get_release({ repo }) {
      await new Promise((r) => setTimeout(r, 200));
      const data = {
        'sharillas/Smart-CG-Pro': ['0.1.0', 'SmartCGPro-0.1.0-setup.exe', 10.4e6],
        'sharillas/Smart-Timer-Pro': ['4.1.1', 'Smart-Timer-Pro-Setup-4.1.1.exe', 76.5e6],
        'sharillas/Smart-Sim-Tool': ['1.5.1', 'Smart.Sim.Tool.Setup.1.5.1.exe', 83.3e6],
        'sharillas/Smart-Player': ['0.1.0', 'Smart-Player-Setup-0.1.0.exe', 50.4e6],
        'sharillas/Smart-Led-Calc': ['1.4.1', 'Smart-Led-Calc_1.4.1_x64-setup.exe', 3.5e6],
        'sharillas/Smart-Cue': ['2.7.0', 'SmartPlayCue-Setup-2.7.0.exe', 141.6e6],
        'sharillas/Smart-Jingle': ['0.3.14', 'Smart.Jingle.Setup.0.3.14.exe', 89.5e6],
        'sharillas/Smart-Tool-Kit': ['0.1.0', 'Smart-Tool-Kit-Setup.exe', 5e6]
      }[repo];
      if (!data) throw 'http:404';
      return {
        version: data[0], tag: 'v' + data[0], published_at: '2026-12-01T10:00:00Z',
        notes: '- Primeira versão', html_url: `https://github.com/${repo}/releases/tag/v${data[0]}`,
        asset_name: data[1], asset_url: `https://github.com/${repo}/releases/download/v${data[0]}/${data[1]}`,
        asset_size: data[2], checked_at: Date.now() / 1000, stale: false
      };
    },
    async get_installed() { return JSON.parse(JSON.stringify(mockInstalled)); },
    async install_app({ id, size }) {
      for (let i = 0; i <= 20; i++) {
        await new Promise((r) => setTimeout(r, 60));
        mockListeners.forEach((f) => f({ payload: { id, phase: 'download', received: (size * i) / 20, total: size } }));
      }
      mockListeners.forEach((f) => f({ payload: { id, phase: 'install', received: 0, total: 0 } }));
      await new Promise((r) => setTimeout(r, 900));
      const rel = S.releases[id];
      mockInstalled[id] = { version: rel.version, exe: 'C:\\x.exe', location: 'C:\\', uninstall: 'x' };
    },
    async uninstall_app({ id }) { await new Promise((r) => setTimeout(r, 900)); delete mockInstalled[id]; },
    async launch_app() {},
    async open_folder() {},
    async open_url({ url }) { window.open(url, '_blank'); },
    async app_info() { return { version: '0.2.0', windows: false, admin: false }; },
    async self_update() {},
    async get_release_auto({ repo }) {
      const r = await fetch(`https://api.github.com/repos/${repo}/releases/latest`);
      if (!r.ok) throw 'http:404';
      const j = await r.json();
      const names = (j.assets || []).map((a) => a.name);
      const name = names.find((n) => /\.exe$/i.test(n) && /setup|install/i.test(n))
        || names.find((n) => /\.exe$/i.test(n))
        || names.find((n) => /\.msi$/i.test(n));
      if (!name) throw 'noasset';
      const asset = j.assets.find((a) => a.name === name);
      return {
        version: (j.tag_name || '').replace(/^v/i, ''), tag: j.tag_name,
        published_at: j.published_at || '', notes: j.body || '', html_url: j.html_url,
        asset_name: name, asset_url: asset.browser_download_url, asset_size: asset.size,
        checked_at: Date.now() / 1000, stale: false
      };
    },
    async publish_catalog({ catalog, releaseNotes }) {
      localStorage.setItem('stk.mockCatalog', catalog);
      return 'https://github.com/sharillas/Smart-Tool-Kit/releases/tag/catalog-mock';
    },
    async get_screenshots({ repo, branch }) {
      const b = branch || 'main';
      for (const name of ['README.md', 'readme.md', 'Readme.md', 'README.markdown']) {
        try {
          const r = await fetch(`https://raw.githubusercontent.com/${repo}/${b}/${name}`);
          if (r.ok) return parseShots(await r.text(), repo, b);
        } catch (_) { /* tenta o nome seguinte */ }
      }
      return [];
    },
    async get_repo_icon({ repo, branch }) {
      const b = branch || 'main';
      // Como o backend real: primeiro os caminhos habituais (sem quota),
      // depois a árvore do repo.
      // Icones quadrados primeiro; logos (wordmark) por ultimo (o loop devolve o 1o que existir).
      const cands = ['icon.png', 'icon.svg', 'app-icon.png', 'app_icon.png', 'appicon.png',
        'app-icon.svg', 'app_icon.svg',
        'assets/icon.png', 'assets/app_icon.png', 'assets/app-icon.png', 'assets/icon.svg',
        'build/icon.png', 'src-tauri/icons/icon.png', 'public/icon.png', 'web/icon.png',
        'images/icon.png', 'resources/icon.png', 'assets/images/icon.png', 'icon.jpg',
        'logo.png', 'logo.svg', 'logo.jpg', 'assets/logo.png', 'assets/logo.svg',
        'public/logo.png', 'img/logo.png', 'images/logo.png', 'static/img/logo.png',
        'resources/logo.png'];
      for (const c of cands) {
        try {
          const r = await fetch(`https://raw.githubusercontent.com/${repo}/${b}/${c}`, { cache: 'no-store' });
          if (r.ok) return `https://raw.githubusercontent.com/${repo}/${b}/${c}`;
        } catch (_) { /* tenta o próximo */ }
      }
      try {
        const tr = await fetch(`https://api.github.com/repos/${repo}/git/trees/${b}?recursive=1`);
        if (tr.ok) {
          const j = await tr.json();
          const paths = (j.tree || []).map((n) => n.path);
          const best = pickRepoIconJs(paths);
          if (best) return `https://raw.githubusercontent.com/${repo}/${b}/${best}`;
        }
      } catch (_) { /* sem ícone */ }
      return null;
    }
  };

  // Escolhe o melhor ícone da árvore (espelho da função Rust pick_repo_icon).
  function pickRepoIconJs(paths) {
    let best = null;
    let bestScore = -Infinity;
    for (const path of paths) {
      const p = path.toLowerCase();
      const bad = ['screenshot', 'screen', 'docs', 'example', 'test', '.github', 'node_modules',
        'dist', 'favicon', 'tray', 'storelogo', 'square', 'icon.ico'];
      if (bad.some((b) => p.includes(b))) continue;
      const file = p.split('/').pop() || p;
      const dir = p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '';
      let s;
      switch (file) {
        case 'icon.png': s = 120; break;
        case 'icon.svg': s = 115; break;
        case 'app-icon.svg': case 'app_icon.svg': s = 110; break;
        case 'app-icon.png': case 'app_icon.png': s = 108; break;
        case 'appicon.png': case 'appicon.svg': s = 100; break;
        case 'logo.png': s = 90; break;
        case 'logo.svg': s = 85; break;
        default: {
          const isImg = /\.(png|svg|jpg|jpeg|webp)$/.test(file);
          if (!isImg) continue;
          s = file.includes('icon') ? 60 : file.includes('logo') ? 55 : 0;
        }
      }
      for (const good of ['assets', 'build', 'src-tauri/icons', 'resources', 'public', 'images', 'app']) {
        if (dir.startsWith(good) || dir === good) { s += 8; break; }
      }
      if (!dir) s += 15;
      s -= (p.match(/\//g) || []).length * 2;
      if (s > bestScore) { bestScore = s; best = path; }
    }
    return best;
  }

  // Extrai imagens de um README (usado pelo mock; o Rust tem a versão real).
  function parseShots(md, repo, branch) {
    const urls = [];
    // Definições reference-style: [id]: url
    const defs = {};
    const defRe = /^\s*\[([^\]]+)\]:\s*(?:<([^>]+)>|(\S+))\s*(?:"[^"]*")?\s*$/gm;
    let dm;
    while ((dm = defRe.exec(md)) !== null) defs[dm[1].toLowerCase()] = dm[2] || dm[3];
    const re = /!\[[^\]]*\]\(([^)\s]+)[^)]*\)|!\[[^\]]*\]\[([^\]]+)\]|<img[^>]+src\s*=\s*["']?([^"'\s>]+)/gi;
    let m;
    while ((m = re.exec(md)) !== null) {
      let raw = (m[1] || m[3] || '').trim();
      if (!raw && m[2]) raw = (defs[m[2].toLowerCase()] || '').trim();
      if (!raw || raw.startsWith('#')) continue;
      let u;
      if (raw.startsWith('http')) {
        u = raw;
        const low = u.toLowerCase();
        const bad = ['shield.io', 'img.shields', 'badge', 'coveralls', 'codecov', 'buymeacoffee', 'paypal', 'ko-fi', 'patreon', 'avatars.githubusercontent', 'travis-ci', 'appveyor', 'github.com/assets', 'deps.dev', 'snyk.io', 'github-readme-stats', 'cdn.rawgit.com', 'workflows/'];
        if (low.endsWith('.svg') || bad.some((b) => low.includes(b))) continue;
      } else {
        if (raw.startsWith('//')) continue;
        const path = raw.split('#')[0].replace(/^\//, '').replace(/^\.\//, '');
        if (!path || path.toLowerCase().endsWith('.svg')) continue;
        u = `https://raw.githubusercontent.com/${repo}/${branch}/${path}`;
      }
      if (!urls.includes(u)) urls.push(u);
      if (urls.length >= 24) break;
    }
    return urls;
  }

  function call(cmd, args = {}) {
    return IS_TAURI ? TAURI.core.invoke(cmd, args) : mock[cmd](args);
  }
  function onProgress(fn) {
    if (IS_TAURI) TAURI.event.listen('smarttoolkit://progress', fn);
    else mockListeners.push(fn);
  }

  // ------------------------------------------------------------ definições
  // Na primeira utilização, segue a língua do sistema: PT para sistemas
  // portugueses, EN para todos os outros. Depois fica como o utilizador escolher.
  const SYS_LANG = (navigator.language || '').toLowerCase().startsWith('pt') ? 'pt' : 'en';
  const DEFAULTS = {
    lang: SYS_LANG, theme: 'dark', checkOnStart: true, view: 'grid', sort: 'name',
    hidden: [], pinned: [], showForks: true, showArchived: true, githubFilter: 'all',
    overrides: {}
  };
  let settings = { ...DEFAULTS };
  try { settings = { ...DEFAULTS, ...JSON.parse(localStorage.getItem('smarttoolkit.settings') || '{}') }; } catch (_) { /* sem storage */ }
  function saveSettings() {
    try { localStorage.setItem('smarttoolkit.settings', JSON.stringify(settings)); } catch (_) { /* ignorar */ }
  }

  // ------------------------------------------------------------ estado
  const S = {
    catalog: null, offline: false, error: null, loading: true, checking: false, checkedAt: 0,
    releases: {}, relErr: {}, installed: {}, icons: {}, busy: {},
    info: { version: '0.0.0', windows: true, admin: false }, launcherRel: null, selfUpdating: false,
    repos: [], reposOffline: false, reposLoaded: false, reposAt: 0,
    tab: 'apps', adminLogged: false, adminCfg: { user: null, pass: null },
    repoIcons: {}, hasToken: false
  };

  // ------------------------------------------------------------ utilitários
  function t(key, vars = {}) {
    const dict = window.I18N[settings.lang] || window.I18N.pt;
    let s = dict[key] ?? window.I18N.pt[key] ?? key;
    for (const [k, v] of Object.entries(vars)) s = s.replaceAll(`{${k}}`, v);
    return s;
  }
  function esc(s) {
    return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }
  function loc(o) {
    if (!o) return '';
    if (typeof o === 'string') return o;
    return o[settings.lang] || o.pt || o.en || '';
  }
  function cmpVer(a, b) {
    const pa = String(a || '').split(/[^0-9]+/).filter(Boolean).map(Number);
    const pb = String(b || '').split(/[^0-9]+/).filter(Boolean).map(Number);
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
      const d = (pa[i] || 0) - (pb[i] || 0);
      if (d) return d > 0 ? 1 : -1;
    }
    return 0;
  }
  function fmtDate(iso) {
    if (!iso) return '—';
    const d = new Date(iso);
    if (isNaN(d)) return '—';
    return new Intl.DateTimeFormat(settings.lang === 'pt' ? 'pt-PT' : 'en-GB', { day: 'numeric', month: 'long', year: 'numeric' }).format(d);
  }
  function fmtSize(b) {
    if (!b) return '—';
    const mb = b / 1048576;
    return `${mb >= 10 ? Math.round(mb) : mb.toFixed(1).replace('.', settings.lang === 'pt' ? ',' : '.')} MB`;
  }
  function errMsg(e) {
    const s = String(e && e.message ? e.message : e);
    if (s === 'cancelled') return t('errCancelled');
    if (s.startsWith('exit:')) return t('errExit', { c: s.slice(5) });
    if (s.startsWith('net:') || s.startsWith('nocatalog')) return t('errNet');
    if (s === 'ratelimit') return t('errRate');
    if (s === 'incomplete') return t('errIncomplete');
    if (s === 'notfound' || s.startsWith('notfound:')) return t('errNotFound');
    if (s === 'nouninstall') return t('errNoUninstall');
    return t('errGeneric', { e: s });
  }
  function toast(msg, kind = 'ok') {
    const el = document.createElement('div');
    el.className = `toast ${kind}`;
    el.textContent = msg;
    $('#toasts').appendChild(el);
    setTimeout(() => el.remove(), kind === 'error' ? 7000 : 4000);
  }

  // ------------------------------------------------------------ dados derivados
  async function sha256hex(s) {
    const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
    return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
  }
  /// Overrides combinados: os publicados no catálogo + os locais (locais ganham).
  function entryOverrides(id) {
    const cat = (S.catalog && S.catalog.overrides && S.catalog.overrides[id]) || {};
    const loc = (settings.overrides && settings.overrides[id]) || {};
    return { ...cat, ...loc };
  }
  function withOverrides(a) {
    const o = entryOverrides(a.id);
    if (!o) return a;
    const merged = { ...a };
    for (const k of ['name', 'nameAccent', 'accent', 'description']) if (o[k] != null && o[k] !== '') merged[k] = o[k];
    for (const k of ['category', 'tagline']) {
      if (o[k] && typeof o[k] === 'object') {
        merged[k] = { ...(a[k] || {}), ...o[k] };
      }
    }
    return merged;
  }
  /// Todas as entradas do catálogo (apps + projetos), mesmo as ocultas — usado no ADMIN.
  function allEntries() {
    const a = (S.catalog && Array.isArray(S.catalog.apps)) ? S.catalog.apps : [];
    const p = (S.catalog && Array.isArray(S.catalog.projects)) ? S.catalog.projects : [];
    return [...a, ...p].map(withOverrides);
  }
  function apps() {
    if (!S.catalog) return [];
    return (Array.isArray(S.catalog.apps) ? S.catalog.apps : [])
      .filter((a) => !settings.hidden.includes(a.id))
      .map(withOverrides);
  }
  const LANG_COLORS = {
    JavaScript: '#f1e05a', TypeScript: '#3178c6', 'C++': '#f34b7d', 'C#': '#178600', C: '#555555',
    Python: '#3572A5', Rust: '#dea584', HTML: '#e34c26', CSS: '#663399', PowerShell: '#012456',
    Shell: '#89e051', Dockerfile: '#384d54', Vue: '#41b883', PHP: '#4F5D95', Go: '#00ADD8',
    Java: '#b07219', Kotlin: '#A97BFF', Swift: '#F05138', Dart: '#00B4AB', Lua: '#000080'
  };
  function langColor(l) { return LANG_COLORS[l] || '#8b949e'; }
  function repoData(repoFull) {
    if (!repoFull) return null;
    const f = repoFull.toLowerCase();
    return (S.repos || []).find((r) => (r.full_name || '').toLowerCase() === f) || null;
  }
  function githubUrl(a) {
    return a.kind === 'repo' ? a.html_url : `https://github.com/${a.repo}`;
  }
  function repoEntry(r) {
    const o = entryOverrides('gh:' + r.name);
    const name = (o.name && o.name.trim()) || r.name;
    const nameAccent = (o.nameAccent && o.nameAccent.trim()) || '';
    const desc = (o.description && o.description.trim()) || r.description || '';
    return {
      id: 'gh:' + r.name, kind: 'repo', name, nameAccent,
      accent: langColor(r.language), icon: null, lang: r.language || null,
      description: desc, tagline: desc,
      category: o.category ? loc(o.category) : null,
      repo: r.full_name, html_url: r.html_url, homepage: r.homepage || null,
      stars: r.stargazers_count || 0, forks: r.forks_count || 0, pushed: r.pushed_at || null,
      fork: !!r.fork, archived: !!r.archived, pinned: settings.pinned.includes(r.name),
      defaultBranch: r.default_branch || 'main',
      silentArgs: ['/S']
    };
  }
  /// Os meus projetos (catálogo + repos meus fixados) — aparecem no separador APLICAÇÕES.
  function myProjects() {
    const list = [];
    const curated = (S.catalog && Array.isArray(S.catalog.projects)) ? S.catalog.projects : [];
    for (const p of curated) {
      if (settings.hidden.includes(p.id)) continue;
      const pp = withOverrides(p);
      const rd = repoData(pp.repo);
      const liveDesc = rd && rd.description ? rd.description : null;
      let tagline;
      let description;
      if (typeof pp.description === 'string') {
        // Descrição editada pelo admin (override): substitui tudo.
        tagline = pp.description;
        description = pp.description;
      } else {
        tagline = liveDesc || loc(pp.tagline);
        description = liveDesc
          ? [liveDesc, loc(pp.description)].filter(Boolean).join('\n\n')
          : `${loc(pp.tagline)}\n\n${loc(pp.description)}`.trim();
      }
      list.push({
        ...pp, kind: 'project', pinned: false,
        tagline,
        description,
        lang: rd && rd.language, stars: rd ? rd.stargazers_count : 0, forks: rd ? rd.forks_count : 0,
        pushed: rd && rd.pushed_at, fork: rd ? !!rd.fork : false, archived: rd ? !!rd.archived : false,
        homepage: pp.website || (rd && rd.homepage) || null,
        defaultBranch: (rd && rd.default_branch) || 'main'
      });
    }
    for (const r of S.repos || []) {
      if (!settings.pinned.includes(r.name)) continue;
      if (r.fork) continue;
      list.push(repoEntry(r));
    }
    return list;
  }

  /// Forks escolhidos pelo admin (fixados no separador GITHUB) — separador FORKS.
  function forks() {
    return (S.repos || [])
      .filter((r) => r.fork && settings.pinned.includes(r.name))
      .map(repoEntry);
  }
  function fullName(a) { return `${a.name || ''}${a.nameAccent || ''}`.trim(); }
  function byLabel(a) {
    if (a.kind === 'repo' && a.repo) {
      const owner = a.repo.split('/')[0];
      return owner && owner.toLowerCase() !== 'sharillas' ? t('byX', { p: owner.toUpperCase() }) : t('by');
    }
    return t('by');
  }
  function appState(a) {
    const inst = S.installed[a.id];
    const rel = S.releases[a.id];
    const canInstall = !!(rel && rel.asset_url);
    const hasUpdate = !!(inst && rel && canInstall && cmpVer(rel.version, inst.version) > 0);
    return { inst, rel, canInstall, hasUpdate, busy: S.busy[a.id] };
  }

  let rafPending = false;
  function renderSoon() {
    if (rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => { rafPending = false; render(); });
  }

  // ------------------------------------------------------------ i18n estático
  function applyI18n() {
    document.documentElement.lang = settings.lang;
    $$('[data-i18n]').forEach((el) => { el.textContent = t(el.dataset.i18n); });
    $$('[data-i18n-title]').forEach((el) => { el.title = t(el.dataset.i18nTitle); });
    $$('[data-i18n-placeholder]').forEach((el) => { el.placeholder = t(el.dataset.i18nPlaceholder); });
  }
  function applyTheme() {
    document.documentElement.dataset.theme = settings.theme;
  }

  // ------------------------------------------------------------ html
  function nameHtml(a) {
    return `<span class="app-name">${esc(a.name)}${a.nameAccent ? `<span class="accent">${esc(a.nameAccent)}</span>` : ''}</span>`;
  }
  // Roda dentada usada como ícone de fallback para projetos/repos sem ícone próprio.
  const GEAR_SVG = `<svg viewBox="0 0 24 24" width="27" height="27" fill="none" stroke="var(--langc, #8b949e)" stroke-width="1.5">
    <path d="M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z"/>
    <path d="M19.4 13.5a7.6 7.6 0 0 0 0-3l2-1.6-2-3.4-2.4 1a7.4 7.4 0 0 0-2.6-1.5L14 2.5h-4l-.4 2.5A7.4 7.4 0 0 0 7 6.5l-2.4-1-2 3.4 2 1.6a7.6 7.6 0 0 0 0 3l-2 1.6 2 3.4 2.4-1a7.4 7.4 0 0 0 2.6 1.5l.4 2.5h4l.4-2.5a7.4 7.4 0 0 0 2.6-1.5l2.4 1 2-3.4Z"/>
  </svg>`;

  function iconHtml(a) {
    const src = S.repoIcons[a.id] || (a.icon ? S.icons[a.icon] : null);
    if (src) return `<img class="app-icon" src="${esc(src)}" alt="">`;
    // Sem ícone próprio: roda dentada na cor da linguagem.
    const c = langColor(a.lang);
    return `<div class="app-icon lang-tile gear" style="--langc:${esc(c)}">${GEAR_SVG}</div>`;
  }

  // ---- APPS ----
  function versionHtml(a, st) {
    if (st.inst && st.hasUpdate) {
      return `<span class="ver update">V${esc(st.inst.version)}<span class="arrow">→</span>V${esc(st.rel.version)}</span>`;
    }
    if (st.inst) return `<span class="ver">V${esc(st.inst.version || '?')}</span>`;
    if (st.rel) return `<span class="ver">V${esc(st.rel.version)}</span>`;
    return `<span class="ver" style="color:var(--dim)">${S.relErr[a.id] ? '—' : '…'}</span>`;
  }

  function busyButton(b) {
    let label = t('working');
    let width = null;
    if (b.phase === 'download') {
      if (b.total > 0) {
        const pct = Math.min(100, Math.floor((b.received / b.total) * 100));
        label = t('downloading', { p: pct + '%' });
        width = pct;
      } else {
        label = t('downloading', { p: fmtSize(b.received) });
      }
    } else if (b.phase === 'queued') label = t('queued');
    else if (b.phase === 'install') label = t('installing');
    else if (b.phase === 'uninstall') label = t('uninstalling');
    const bar = width === null ? '<i class="bar indet"></i>' : `<i class="bar" style="width:${width}%"></i>`;
    return `<button class="btn main busy" disabled>${bar}<span>${esc(label)}</span></button>`;
  }

  function actionsHtml(a, st) {
    const more = `<button class="btn more" data-act="menu" data-id="${esc(a.id)}" title="…">…</button>`;
    if (st.busy) return busyButton(st.busy) + more;
    if (st.inst) {
      const open = `<button class="btn main" data-act="open" data-id="${esc(a.id)}">${t('open')}</button>`;
      const upd = st.hasUpdate
        ? `<button class="btn warn" style="padding:0 14px" data-act="update" data-id="${esc(a.id)}">${t('update')}</button>`
        : '';
      return open + upd + more;
    }
    const dis = !st.canInstall ? 'disabled' : '';
    return `<button class="btn main primary" data-act="install" data-id="${esc(a.id)}" ${dis}>${t('install')}</button>${more}`;
  }

  function statusLine(a, st) {
    if (st.inst) {
      const badge = st.hasUpdate ? `<span class="badge state-badge update">${t('updateAvailable')}</span>` : '';
      const d = st.rel && st.rel.published_at ? `<div class="meta">${esc(t('lastUpdate', { d: fmtDate(st.rel.published_at) }))}</div>` : '';
      return badge + d;
    }
    if (!st.rel) {
      if (S.relErr[a.id]) return `<div class="meta">${esc(String(S.relErr[a.id]).startsWith('http:404') ? t('noRelease') : errMsg(S.relErr[a.id]))}</div>`;
      return `<div class="meta">${t('checking')}</div>`;
    }
    if (!st.canInstall) return `<div class="meta">${t('noAsset')}</div>`;
    return `<span class="badge state-badge">${t('available')}</span>
      ${st.rel.asset_size ? `<div class="meta">${esc(t('downloadSize', { s: fmtSize(st.rel.asset_size) }))}</div>` : ''}`;
  }

  function appCard(a) {
    const st = appState(a);
    return `<article class="card" style="--accent:${esc(a.accent || '#22d3ee')}" data-act="info" data-id="${esc(a.id)}">
      <div class="card-top"><span class="ver-wrap">${versionHtml(a, st)}</span>
        <span class="mono dim">INFO</span></div>
      <div class="card-body">
        <div class="head">${iconHtml(a)}
          <div><div class="app-name-row">${nameHtml(a)}<span class="badge">${esc(byLabel(a))}</span></div>
          <div class="category">${esc(loc(a.category))}</div></div>
        </div>
        <div class="tagline">${esc(loc(a.tagline))}</div>
        <div class="desc">${esc(loc(a.description))}</div>
        ${statusLine(a, st)}
      </div>
      <div class="actions">${actionsHtml(a, st)}</div>
    </article>`;
  }

  function appRow(a) {
    const st = appState(a);
    return `<div class="row" style="--accent:${esc(a.accent || '#22d3ee')}">
      ${iconHtml(a)}
      <div>${nameHtml(a)}<div class="category">${esc(loc(a.category))}</div></div>
      ${versionHtml(a, st)}
      <div class="tagline">${esc(loc(a.tagline))}</div>
      <div class="actions">${actionsHtml(a, st)}</div>
    </div>`;
  }

  // ---- PROJETOS ----
  function badges(a) {
    let h = '';
    if (a.lang) h += `<span class="badge lang-badge" style="--langc:${esc(langColor(a.lang))}"><i class="dot"></i>${esc(a.lang.toUpperCase())}</span>`;
    if (a.fork) h += `<span class="badge">${esc(t('fork'))}</span>`;
    if (a.archived) h += `<span class="badge warn-badge">${esc(t('archived'))}</span>`;
    if (a.pinned) h += `<span class="badge ok-badge">★ ${esc(t('pinned'))}</span>`;
    return h;
  }
  function starsHtml(a) {
    if (!a.stars && !a.forks && !a.pushed) return '';
    let s = '';
    if (a.stars) s += `<span class="meta-item">★ ${a.stars}</span>`;
    if (a.forks) s += `<span class="meta-item">⑂ ${a.forks}</span>`;
    if (a.pushed) s += `<span class="meta-item">${esc(t('repoUpdated', { d: fmtDate(a.pushed) }))}</span>`;
    return `<div class="meta">${s}</div>`;
  }
  function projectCard(a) {
    const website = a.homepage ? `<button class="btn" data-act="website" data-id="${esc(a.id)}">SITE ↗</button>` : '';
    const st = a.kind === 'repo' ? appState(a) : null;
    const hasActions = !!(st && (st.rel || st.inst));
    const ver = st && st.rel
      ? `<span class="ver">V${esc(st.rel.version)}</span>`
      : '<span class="mono dim">INFO</span>';
    const actions = hasActions
      ? actionsHtml(a, st)
      : `<button class="btn main primary" data-act="info" data-id="${esc(a.id)}">${esc(t('btnInfo'))}</button>${website}<button class="btn more" data-act="menu" data-id="${esc(a.id)}" title="…">…</button>`;
    return `<article class="card" style="--accent:${esc(a.accent || '#22d3ee')}" data-act="info" data-id="${esc(a.id)}">
      <div class="card-top"><span class="mono dim">${esc(a.repo)}</span>
        ${ver}</div>
      <div class="card-body">
        <div class="head">${iconHtml(a)}
          <div><div class="app-name-row">${nameHtml(a)}${badges(a)}</div>
          ${a.category ? `<div class="category">${esc(loc(a.category))}</div>` : ''}</div>
        </div>
        <div class="tagline">${esc((a.tagline || '').trim())}</div>
        ${starsHtml(a)}
      </div>
      <div class="actions">${actions}</div>
    </article>`;
  }
  function projectRow(a) {
    const st = a.kind === 'repo' ? appState(a) : null;
    const hasActions = !!(st && (st.rel || st.inst));
    const actions = hasActions
      ? actionsHtml(a, st)
      : `<button class="btn main primary" data-act="info" data-id="${esc(a.id)}">${esc(t('btnInfo'))}</button><button class="btn more" data-act="menu" data-id="${esc(a.id)}" title="…">…</button>`;
    return `<div class="row" style="--accent:${esc(a.accent || '#22d3ee')}" data-act="info" data-id="${esc(a.id)}">
      ${iconHtml(a)}
      <div>${nameHtml(a)}<div class="category">${esc((a.tagline || '').trim())}</div></div>
      <div class="badges-cell">${badges(a)}</div>
      <div class="meta">${starsHtml(a).replace('<div class="meta">', '').replace('</div>', '')}</div>
      <div class="actions">${actions}</div>
    </div>`;
  }

  // ---- GITHUB ----
  function ghFiltersHtml() {
    const chip = (val, label) => `<button class="chip ${settings.githubFilter === val ? 'active' : ''}" data-act="gh-filter" data-val="${val}">${esc(label)}</button>`;
    const sw = (key, label) => `<span class="sw-label">${esc(label)}</span>
      <button class="switch ${settings[key] ? 'on' : ''}" data-act="toggle-gh" data-key="${key}"></button>`;
    return `<div class="gh-toolbar">
      <div class="chips">${chip('all', t('filterAll'))}${chip('own', t('filterOwn'))}${chip('forks', t('filterForks'))}</div>
      <div class="switches">${sw('showForks', t('sShowForks'))}${sw('showArchived', t('sShowArchived'))}</div>
      <div class="spacer"></div>
      <span class="gh-hint">★ ${esc(t('githubPinHint'))}</span>
    </div>`;
  }
  function repoRow(r) {
    const pinned = settings.pinned.includes(r.name);
    const star = pinned ? '★' : '☆';
    let b = '';
    if (r.fork) b += `<span class="badge">${esc(t('fork'))}</span>`;
    if (r.archived) b += `<span class="badge warn-badge">${esc(t('archived'))}</span>`;
    const lang = r.language
      ? `<span class="lang-dot" style="--langc:${esc(langColor(r.language))}" title="${esc(r.language)}"></span><span class="lang-name">${esc(r.language)}</span>`
      : '';
    const stars = r.stargazers_count ? `<span class="stat">★ ${r.stargazers_count}</span>` : '';
    const forks = r.forks_count ? `<span class="stat">⑂ ${r.forks_count}</span>` : '';
    return `<div class="repo-row ${pinned ? 'pinned' : ''}" data-act="info" data-id="${esc('gh:' + r.name)}">
      <button class="pin-btn ${pinned ? 'on' : ''}" data-act="pin-repo" data-name="${esc(r.name)}" title="${esc(pinned ? t('menuUnpin') : t('menuPin'))}">${star}</button>
      <div class="repo-main">
        <div class="repo-name-row"><span class="repo-name">${esc(r.name)}</span>${b}
          <span class="repo-full">${esc(r.full_name)}</span></div>
        <div class="repo-desc">${esc(r.description || '')}</div>
      </div>
      <div class="repo-side">
        <div class="repo-meta">${lang}${stars}${forks}</div>
        <div class="repo-updated">${esc(t('repoUpdated', { d: fmtDate(r.pushed_at) }))}</div>
      </div>
      <button class="btn" data-act="info" data-id="${esc('gh:' + r.name)}">${esc(t('btnInfo'))}</button>
    </div>`;
  }
  function filteredRepos() {
    let list = S.repos.slice();
    if (settings.githubFilter === 'own') list = list.filter((r) => !r.fork);
    else if (settings.githubFilter === 'forks') list = list.filter((r) => r.fork);
    if (!settings.showForks) list = list.filter((r) => !r.fork);
    if (!settings.showArchived) list = list.filter((r) => !r.archived);
    const q = $('#search').value.trim().toLowerCase();
    if (q) {
      list = list.filter((r) => [r.name, r.full_name, r.description, r.language, ...(r.topics || [])].join(' ').toLowerCase().includes(q));
    }
    list.sort((x, y) => {
      const px = settings.pinned.includes(x.name) ? 0 : 1;
      const py = settings.pinned.includes(y.name) ? 0 : 1;
      if (px !== py) return px - py;
      return sortCmp(x.name, y.name, x.pushed_at, y.pushed_at, x.stargazers_count, y.stargazers_count);
    });
    return list;
  }
  function sortCmp(nx, ny, ux, uy, sx, sy) {
    if (settings.sort === 'name-desc') return ny.localeCompare(nx, undefined, { sensitivity: 'base' });
    if (settings.sort === 'updated') return (Date.parse(uy || 0) || 0) - (Date.parse(ux || 0) || 0);
    if (settings.sort === 'stars') return (sy || 0) - (sx || 0);
    return nx.localeCompare(ny, undefined, { sensitivity: 'base' });
  }

  // ------------------------------------------------------------ desenho
  function filteredApps() {
    const q = $('#search').value.trim().toLowerCase();
    const hay = (a) => [fullName(a), a.id, a.repo, ...['category', 'tagline', 'description'].flatMap((k) => Object.values(a[k] || {}))]
      .join(' ').toLowerCase();
    const appsList = apps().filter((a) => (!q || hay(a).includes(q)));
    appsList.sort((x, y) => sortCmp(fullName(x), fullName(y),
      (S.releases[x.id] || {}).published_at, (S.releases[y.id] || {}).published_at, 0, 0));
    const mine = myProjects().filter((a) => (!q || hay(a).includes(q)));
    mine.sort((x, y) => sortCmp(fullName(x), fullName(y), x.pushed, y.pushed, x.stars, y.stars));
    return { appsList, mine };
  }
  function filteredForks() {
    const q = $('#search').value.trim().toLowerCase();
    let list = forks().filter((a) => {
      if (!q) return true;
      const hay = [fullName(a), a.id, a.repo, a.description, a.lang || '', ...['category', 'tagline'].flatMap((k) => Object.values(a[k] || {}))]
        .join(' ').toLowerCase();
      return hay.includes(q);
    });
    list.sort((x, y) => sortCmp(fullName(x), fullName(y), x.pushed, y.pushed, x.stars, y.stars));
    return list;
  }

  function blockHtml(arr, cardFn, rowFn) {
    return settings.view === 'list'
      ? `<div class="list">${arr.map(rowFn).join('')}</div>`
      : `<div class="grid">${arr.map(cardFn).join('')}</div>`;
  }

  function renderApps() {
    const c = $('#content');
    if (S.error) {
      c.innerHTML = `<div class="empty">${esc(t('loadError'))}<br><small>${esc(errMsg(S.error))}</small><br><br>
        <button class="btn" style="padding:0 18px" data-act="retry">${t('retry')}</button></div>`;
      return;
    }
    if (S.loading) {
      c.innerHTML = `<div class="grid">${'<div class="skeleton"></div>'.repeat(3)}</div>`;
      return;
    }
    const { appsList, mine } = filteredApps();
    if (!appsList.length && !mine.length) {
      c.innerHTML = `<div class="empty">${t('noResults')}</div>`;
      return;
    }
    const inst = appsList.filter((a) => S.installed[a.id]);
    const rest = appsList.filter((a) => !S.installed[a.id]);
    let h = '';
    if (inst.length) h += `<div class="section-title">${t('installed')}</div>${blockHtml(inst, appCard, appRow)}`;
    if (rest.length) h += `<div class="section-title">${t('notInstalled')}</div>${blockHtml(rest, appCard, appRow)}`;
    if (mine.length) h += `<div class="section-title">${t('projectsTitle')}</div>${blockHtml(mine, projectCard, projectRow)}`;
    c.innerHTML = h;
  }

  function renderForks() {
    const c = $('#content-forks');
    if (S.error) {
      c.innerHTML = `<div class="empty">${esc(t('loadError'))}<br><small>${esc(errMsg(S.error))}</small></div>`;
      return;
    }
    if (S.loading) {
      c.innerHTML = `<div class="grid">${'<div class="skeleton"></div>'.repeat(3)}</div>`;
      return;
    }
    const list = filteredForks();
    if (!list.length) {
      c.innerHTML = `<div class="empty">${t('forksEmpty')}</div>`;
      return;
    }
    c.innerHTML = `<div class="section-title">${t('forksTitle')} · ${list.length}</div>${blockHtml(list, projectCard, projectRow)}`;
  }

  function renderGithub() {
    const f = $('#github-filters');
    f.innerHTML = ghFiltersHtml();
    const c = $('#content-github');
    if (S.error) {
      c.innerHTML = `<div class="empty">${esc(t('loadError'))}<br><small>${esc(errMsg(S.error))}</small></div>`;
      return;
    }
    if (!S.reposLoaded) {
      c.innerHTML = `<div class="empty">${t('checking')}</div>`;
      return;
    }
    const list = filteredRepos();
    if (!list.length) {
      c.innerHTML = `<div class="empty">${t('noRepos')}</div>`;
      return;
    }
    c.innerHTML = `<div class="section-title">${t('githubAll')} · ${list.length}</div>
      <div class="repo-list">${list.map(repoRow).join('')}</div>`;
  }

  function render() {
    $('#apps-view').classList.toggle('hidden', S.tab !== 'apps');
    $('#forks-view').classList.toggle('hidden', S.tab !== 'forks');
    $('#github-view').classList.toggle('hidden', S.tab !== 'github');
    $('#admin-view').classList.toggle('hidden', S.tab !== 'admin');
    $('#view-seg').classList.toggle('hidden', S.tab === 'github' || S.tab === 'admin');
    // O separador ADMIN só existe no build de administração; o GITHUB só com
    // sessão de admin — o Hub distribuído não mostra nenhum dos dois.
    $$('.tab[data-tab="admin"]').forEach((b) => b.classList.toggle('hidden', !S.info.admin));
    if (!S.info.admin && S.tab === 'admin') S.tab = 'apps';
    // O GITHUB só existe para o administrador gerir fixados.
    $$('.tab[data-tab="github"]').forEach((b) => b.classList.toggle('hidden', !S.adminLogged));
    if (S.tab === 'github' && !S.adminLogged) S.tab = 'apps';
    if (S.tab === 'apps') renderApps();
    else if (S.tab === 'forks') renderForks();
    else if (S.tab === 'github') renderGithub();
    else if (window.STKAdmin) window.STKAdmin.renderAdmin();
    renderStatus();
  }

  function renderStatus() {
    const bar = $('.statusbar');
    bar.classList.toggle('offline', S.offline || (S.tab === 'github' && S.reposOffline));
    let txt;
    if (S.offline) txt = t('offline');
    else if (S.tab === 'github' && S.reposOffline) txt = t('reposOffline');
    else if (S.checking || !S.checkedAt) txt = t('checking').toUpperCase();
    else {
      const mins = Math.floor((Date.now() - S.checkedAt) / 60000);
      const ago = mins < 1 ? t('justNow') : mins < 60 ? t('minAgo', { n: mins }) : t('hoursAgo', { n: Math.floor(mins / 60) });
      txt = t('checkedAgo', { t: ago });
    }
    if (!S.info.windows) txt += ' · ' + t('notWindows').toUpperCase();
    $('#status').textContent = txt;
  }

  function renderSelfBanner() {
    const el = $('#self-update');
    const r = S.launcherRel;
    if (S.selfUpdating) {
      el.innerHTML = `<span>${esc(t('selfUpdating'))}</span>`;
      el.classList.remove('hidden');
      return;
    }
    if (r && r.asset_url && cmpVer(r.version, S.info.version) > 0) {
      el.innerHTML = `<span>${esc(t('selfUpdate', { v: r.version }))}</span><div class="spacer"></div>
        <button class="btn" data-act="self-notes">${esc(t('menuNotes'))}</button>
        <button class="btn primary" data-act="self-update">${t('selfUpdateBtn')}</button>`;
      el.classList.remove('hidden');
    } else el.classList.add('hidden');
  }

  // ------------------------------------------------------------ dados
  async function refreshInstalled() {
    const appSpecs = apps().map((a) => ({ id: a.id, detect: a.detect || {}, exe: a.exe || null, exeSearch: a.exeSearch || [] }));
    // Repos fixados: tentar detetar a instalação pelo nome do repositório.
    const repoSpecs = (S.repos || [])
      .filter((r) => settings.pinned.includes(r.name))
      .map((r) => ({ id: 'gh:' + r.name, detect: { displayName: r.name }, exe: null, exeSearch: [] }));
    const specs = [...appSpecs, ...repoSpecs];
    try { S.installed = await call('get_installed', { specs }); } catch (e) { toast(errMsg(e), 'error'); }
  }

  async function checkSelf(force) {
    const l = S.catalog && S.catalog.launcher;
    if (!l) return;
    try { S.launcherRel = await call('get_release', { repo: l.repo, asset: l.asset, force }); } catch (_) { /* sem release ainda */ }
    renderSelfBanner();
  }

  async function loadRepos(force) {
    const gh = S.catalog && S.catalog.github;
    if (!gh || !gh.listAll) { S.reposLoaded = true; return; }
    try {
      const r = await call('get_repos', { user: gh.user || 'sharillas', force: !!force });
      // Regra: o repo do próprio Smart Tool-Kit nunca aparece no catálogo/hub.
      S.repos = (r.repos || []).filter((x) => x.name !== 'Smart-Tool-Kit');
      S.reposOffline = !!r.offline;
      S.reposAt = r.fetched_at;
      S.reposLoaded = true;
    } catch (e) {
      S.repos = [];
      S.reposLoaded = true;
      toast(errMsg(e), 'error');
    }
    loadRepoIcons();
    loadRepoReleases();
    renderSoon();
  }

  /// Releases automáticas dos repos fixados e forks (forks usam as releases
  /// do repositório original). 4 trabalhadores para não afogar a ligação.
  function loadRepoReleases() {
    const queue = [...myProjects(), ...forks()].filter((a) => a.kind === 'repo');
    const worker = async () => {
      while (queue.length) {
        const a = queue.shift();
        try {
          const r = await call('get_release_auto', { repo: a.repo, force: false });
          S.releases[a.id] = r;
          renderSoon();
        } catch (_) { /* sem releases com instalador */ }
      }
    };
    for (let i = 0; i < 4; i++) worker();
  }

  /// Vai buscar o ícone real de cada projeto/fork ao próprio repositório
  /// (com cache de 7 dias no backend). Enquanto não chega, mostra o do catálogo.
  /// Usa 4 "trabalhadores" para não afogar a ligação no modo de pré-visualização.
  function loadRepoIcons() {
    const queue = [...myProjects(), ...forks()].filter((a) => S.repoIcons[a.id] === undefined);
    queue.forEach((a) => { S.repoIcons[a.id] = null; });
    const worker = async () => {
      while (queue.length) {
        const a = queue.shift();
        const rd = repoData(a.repo);
        const branch = (rd && rd.default_branch) || a.defaultBranch || 'main';
        try {
          const u = await call('get_repo_icon', { repo: a.repo, branch });
          if (u) { S.repoIcons[a.id] = u; renderSoon(); }
        } catch (_) { /* mantém o ícone do catálogo */ }
      }
    };
    for (let i = 0; i < 4; i++) worker();
  }

  async function load(force) {
    if (S.checking) return;
    S.checking = true;
    $('#btn-refresh').classList.add('spin');
    try {
      const c = await call('get_catalog');
      S.catalog = c.catalog;
      S.offline = !!c.offline;
      S.error = null;
    } catch (e) {
      S.error = e;
      S.loading = false;
      S.checking = false;
      $('#btn-refresh').classList.remove('spin');
      render();
      return;
    }
    S.loading = false;
    render();

    [...apps(), ...(S.catalog.projects || [])].forEach((a) => {
      if (a.icon && !S.icons[a.icon]) {
        call('get_icon', { path: a.icon }).then((u) => { S.icons[a.icon] = u; renderSoon(); }).catch(() => {});
      }
    });
    const rel = apps().map((a) => call('get_release', { repo: a.repo, asset: a.asset, force })
      .then((r) => { S.releases[a.id] = r; delete S.relErr[a.id]; if (r.stale) S.offline = true; })
      .catch((e) => { S.relErr[a.id] = String(e); })
      .finally(renderSoon));
    await Promise.all([refreshInstalled(), ...rel, checkSelf(force), loadRepos(force)]);
    S.checking = false;
    S.checkedAt = Date.now();
    $('#btn-refresh').classList.remove('spin');
    render();
  }

  // ------------------------------------------------------------ ações
  async function doInstall(a, kind) {
    const st = appState(a);
    if (!st.rel || !st.rel.asset_url || S.busy[a.id]) return;
    S.busy[a.id] = { phase: 'download', received: 0, total: st.rel.asset_size || 0 };
    render();
    try {
      await call('install_app', {
        id: a.id, url: st.rel.asset_url, fileName: st.rel.asset_name, size: st.rel.asset_size || 0, silentArgs: a.silentArgs || []
      });
      delete S.busy[a.id];
      await refreshInstalled();
      toast(kind === 'update' ? t('doneUpdate', { n: fullName(a), v: st.rel.version }) : t('doneInstall', { n: fullName(a) }));
    } catch (e) {
      delete S.busy[a.id];
      toast(errMsg(e), 'error');
    }
    render();
  }

  async function doUninstall(a) {
    const inst = S.installed[a.id];
    if (!inst || S.busy[a.id]) return;
    S.busy[a.id] = { phase: 'uninstall', received: 0, total: 0 };
    render();
    try {
      await call('uninstall_app', { id: a.id, uninstall: inst.uninstall || null, quiet: inst.quiet || null, args: a.uninstallArgs || [] });
      delete S.busy[a.id];
      await refreshInstalled();
      toast(t('doneUninstall', { n: fullName(a) }));
    } catch (e) {
      delete S.busy[a.id];
      toast(errMsg(e), 'error');
    }
    render();
  }

  async function doOpen(a) {
    const inst = S.installed[a.id];
    if (!inst || !inst.exe) return toast(t('errNotFound'), 'error');
    try { await call('launch_app', { path: inst.exe }); } catch (e) { toast(errMsg(e), 'error'); }
  }

  async function doSelfUpdate() {
    const r = S.launcherRel;
    const l = S.catalog && S.catalog.launcher;
    if (!r || !r.asset_url || !l) return;
    S.selfUpdating = true;
    renderSelfBanner();
    try {
      await call('self_update', { url: r.asset_url, fileName: r.asset_name, size: r.asset_size || 0, silentArgs: l.silentArgs || ['/S'] });
    } catch (e) {
      S.selfUpdating = false;
      renderSelfBanner();
      toast(errMsg(e), 'error');
    }
  }

  function findEntry(id) {
    const fromCatalog = allEntries().find((a) => a.id === id);
    if (fromCatalog) return fromCatalog;
    const fromMine = myProjects().find((a) => a.id === id);
    if (fromMine) return fromMine;
    const fromForks = forks().find((a) => a.id === id);
    if (fromForks) return fromForks;
    if (id && id.startsWith('gh:')) {
      const r = (S.repos || []).find((x) => x.name === id.slice(3));
      return r ? repoEntry(r) : null;
    }
    return null;
  }

  // ------------------------------------------------------------ menu "…"
  function openMenu(btn, a) {
    const st = appState(a);
    const hasInstall = !!(st.rel || st.inst);
    const items = [];
    const lock = !!st.busy;
    if (hasInstall) {
      if (st.inst) {
        items.push(['open', t('menuOpen')]);
        if (st.hasUpdate && !lock) items.push(['update', t('menuUpdate')]);
        if (st.canInstall && !lock) items.push(['reinstall', t('menuReinstall')]);
      } else if (st.canInstall && !lock) {
        items.push(['install', t('install').charAt(0) + t('install').slice(1).toLowerCase()]);
      }
      if (st.rel) items.push(['notes', t('menuNotes')]);
      if (st.inst && st.inst.location) items.push(['folder', t('menuFolder')]);
      if (a.website) items.push(['website', t('menuWebsite')]);
      if (S.adminLogged) items.push(['github', t('menuGithub')]);
      if (st.inst && !lock) items.push(['-'], ['uninstall', t('menuUninstall'), 'danger']);
    } else {
      if (a.homepage) items.push(['website', t('menuWebsite')]);
      if (S.adminLogged) items.push(['github', t('menuGithub')]);
      if (a.kind === 'repo') {
        if (S.adminLogged) items.push(a.pinned ? ['unpin', t('menuUnpin')] : ['pin', t('menuPin')]);
      } else {
        if (S.adminLogged) items.push(settings.hidden.includes(a.id) ? ['show', t('menuShow')] : ['hide', t('menuHide')]);
      }
    }
    const m = $('#menu');
    if (!items.length) return;
    m.innerHTML = items.map(([act, label, cls]) => (act === '-' ? '<hr>'
      : `<button data-act="${act}" data-id="${esc(a.id)}" class="${cls || ''}">${esc(label)}</button>`)).join('');
    m.classList.remove('hidden');
    const r = btn.getBoundingClientRect();
    const mw = m.offsetWidth;
    const mh = m.offsetHeight;
    let left = Math.min(r.right - mw, window.innerWidth - mw - 8);
    let top = r.bottom + 4;
    if (top + mh > window.innerHeight - 8) top = r.top - mh - 4;
    m.style.left = Math.max(8, left) + 'px';
    m.style.top = Math.max(8, top) + 'px';
  }
  function closeMenu() { $('#menu').classList.add('hidden'); }

  // ------------------------------------------------------------ modais
  function modal(html) {
    $('#modal-box').innerHTML = html;
    $('#modal').classList.remove('hidden');
  }
  function closeModal() { $('#modal').classList.add('hidden'); }

  function showNotes(title, notes) {
    modal(`<div class="modal-head"><span>${esc(title)}</span></div>
      <div class="modal-body"><div class="notes">${esc(notes && notes.trim() ? notes.trim() : t('noNotes'))}</div></div>
      <div class="modal-foot"><button class="btn" data-act="close-modal">${esc(t('close').toUpperCase())}</button></div>`);
  }

  function confirmUninstall(a) {
    modal(`<div class="modal-head"><span>${esc(t('confirmUninstall', { n: fullName(a) }).toUpperCase())}</span></div>
      <div class="modal-body">${esc(t('confirmUninstallText'))}</div>
      <div class="modal-foot">
        <button class="btn" data-act="close-modal">${esc(t('cancel').toUpperCase())}</button>
        <button class="btn danger" data-act="confirm-uninstall" data-id="${esc(a.id)}">${esc(t('menuUninstall').toUpperCase())}</button>
      </div>`);
  }

  function showInfo(a) {
    const rd = repoData(a.repo);
    const branch = a.defaultBranch || (rd && rd.default_branch) || 'main';
    const descRaw = typeof a.description === 'string'
      ? (a.description || a.tagline || '')
      : `${loc(a.tagline)}\n\n${loc(a.description)}`.trim();
    modal(`<div class="modal-head"><span>${esc(fullName(a))}</span>
        <button class="gh-link" data-act="close-modal">✕</button></div>
      <div class="modal-body info-body">
        <div class="mono dim">${esc(a.repo || '')}</div>
        <div class="info-desc">${esc(String(descRaw).trim() || '—')}</div>
        <div id="shots"><div class="hint">${esc(t('shotsLoading'))}</div></div>
      </div>
      <div class="modal-foot"><button class="btn" data-act="close-modal">${esc(t('close').toUpperCase())}</button></div>`);
    call('get_screenshots', { repo: a.repo, branch }).then((urls) => {
      const box = $('#shots');
      if (!box) return;
      const ov = entryOverrides(a.id);
      let list = urls || [];
      if (ov.shotsRemove) list = list.filter((u) => !ov.shotsRemove.includes(u));
      if (ov.shotsAdd) list = [...ov.shotsAdd.filter((u) => !(ov.shotsRemove || []).includes(u)), ...list];
      if (list.length) {
        box.innerHTML = `<div class="sub-title">${esc(t('shotsTitle'))}</div>
          <div class="shot-grid">${list.map((u) => `<img class="shot" src="${esc(u)}" alt="" data-act="img-open" data-url="${esc(u)}" title="${esc(t('openFull'))}" onerror="this.remove()">`).join('')}</div>`;
      } else box.innerHTML = '';
    }).catch(() => { const box = $('#shots'); if (box) box.innerHTML = ''; });
  }

  function exportConfig() {
    const data = JSON.stringify({
      hidden: settings.hidden, pinned: settings.pinned,
      showForks: settings.showForks, showArchived: settings.showArchived,
      overrides: settings.overrides
    }, null, 2);
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(data).then(
        () => toast(t('admExportOk')),
        () => modal(`<div class="modal-head"><span>${esc(t('admExport'))}</span></div>
          <div class="modal-body"><p class="hint">${esc(t('admExportErr'))}</p>
          <textarea rows="12" style="width:100%" readonly>${esc(data)}</textarea></div>
          <div class="modal-foot"><button class="btn" data-act="close-modal">${esc(t('close').toUpperCase())}</button></div>`)
      );
    } else {
      modal(`<div class="modal-head"><span>${esc(t('admExport'))}</span></div>
        <div class="modal-body"><textarea rows="12" style="width:100%" readonly>${esc(data)}</textarea></div>
        <div class="modal-foot"><button class="btn" data-act="close-modal">${esc(t('close').toUpperCase())}</button></div>`);
    }
  }

  function showSettings() {
    const seg = (key, opts) => `<div class="seg">${opts.map(([v, label]) =>
      `<button class="${settings[key] === v ? 'active' : ''}" data-act="set" data-key="${key}" data-val="${v}">${esc(label)}</button>`).join('')}</div>`;
    modal(`<div class="modal-head"><span>${esc(t('settings').toUpperCase())}</span>
        <button class="gh-link" data-act="close-modal">✕</button></div>
      <div class="modal-body">
        <div class="setting"><span>${esc(t('sLanguage'))}</span>${seg('lang', [['pt', 'Português'], ['en', 'English']])}</div>
        <div class="setting"><span>${esc(t('sTheme'))}</span>${seg('theme', [['dark', t('sDark')], ['light', t('sLight')]])}</div>
        <div class="setting"><span>${esc(t('sCheckStart'))}</span>
          <button class="switch ${settings.checkOnStart ? 'on' : ''}" data-act="toggle-check"></button></div>
        <div class="sub-title">${esc(t('sAbout').toUpperCase())}</div>
        <div class="about" style="margin-top:0;border-top:0;padding-top:4px">
          <img src="logo-big.png" alt="">
          <div><b>Smart Tool-Kit</b> <span style="color:var(--dim)">${esc(t('sVersion', { v: S.info.version }))}</span>
            <p>${esc(t('sAboutText'))}</p>
            <p>${esc(t('sMadeBy'))} · <button class="link" data-act="author">github.com/sharillas</button></p>
          </div>
        </div>
      </div>
      <div class="modal-foot"><button class="btn" data-act="check-self">${esc(t('sCheckSelf').toUpperCase())}</button></div>`);
  }

  // ------------------------------------------------------------ eventos
  document.addEventListener('click', async (ev) => {
    const el = ev.target.closest('[data-act]');
    if (!$('#menu').contains(ev.target) && !(el && el.dataset.act === 'menu')) closeMenu();
    if (ev.target.id === 'modal') return closeModal();
    if (!el || el.disabled) return;
    const a = el.dataset.id ? findEntry(el.dataset.id) : null;
    const act = el.dataset.act;
    if (el.closest('#menu')) closeMenu();

    switch (act) {
      case 'info': return showInfo(a);
      case 'img-open': return call('open_url', { url: el.dataset.url }).catch(() => {});
      case 'menu': return openMenu(el, a);
      case 'open': return doOpen(a);
      case 'install': return doInstall(a, 'install');
      case 'reinstall': return doInstall(a, 'install');
      case 'update': return doInstall(a, 'update');
      case 'uninstall': return confirmUninstall(a);
      case 'confirm-uninstall': closeModal(); return doUninstall(a);
      case 'notes': {
        const r = S.releases[a.id];
        return showNotes(t('notesTitle', { n: fullName(a), v: r ? r.version : '' }), r && r.notes);
      }
      case 'folder': return call('open_folder', { path: S.installed[a.id].location }).catch((e) => toast(errMsg(e), 'error'));
      case 'github': return call('open_url', { url: githubUrl(a) }).catch(() => {});
      case 'repo-open': return call('open_url', { url: el.dataset.url }).catch(() => {});
      case 'website': return call('open_url', { url: a.homepage }).catch(() => {});
      case 'author': return call('open_url', { url: 'https://github.com/sharillas' }).catch(() => {});
      case 'pin-repo': {
        const name = el.dataset.name;
        settings.pinned = settings.pinned.includes(name)
          ? settings.pinned.filter((n) => n !== name)
          : [...settings.pinned, name];
        saveSettings();
        return render();
      }
      case 'pin': {
        if (a.kind === 'repo' && a.repo) settings.pinned = [...new Set([...settings.pinned, a.repo.split('/')[1]])];
        saveSettings();
        return render();
      }
      case 'unpin': {
        if (a.kind === 'repo' && a.repo) settings.pinned = settings.pinned.filter((n) => n !== a.repo.split('/')[1]);
        saveSettings();
        return render();
      }
      case 'hide': settings.hidden = [...new Set([...settings.hidden, a.id])]; saveSettings(); return render();
      case 'show': settings.hidden = settings.hidden.filter((i) => i !== a.id); saveSettings(); return render();
      case 'toggle-project': {
        const id = el.dataset.id;
        settings.hidden = settings.hidden.includes(id)
          ? settings.hidden.filter((i) => i !== id)
          : [...settings.hidden, id];
        saveSettings();
        el.classList.toggle('on', !settings.hidden.includes(id));
        return render();
      }
      case 'gh-filter': settings.githubFilter = el.dataset.val; saveSettings(); return render();
      case 'toggle-gh': settings[el.dataset.key] = !settings[el.dataset.key]; saveSettings();
        el.classList.toggle('on', settings[el.dataset.key]);
        return render();
      case 'retry': S.loading = true; render(); return load(true);
      case 'close-modal': return closeModal();
      case 'self-update': return doSelfUpdate();
      case 'self-notes': return showNotes(t('notesTitle', { n: 'Smart Tool-Kit', v: S.launcherRel.version }), S.launcherRel.notes);
      case 'set':
        settings[el.dataset.key] = el.dataset.val;
        saveSettings(); applyTheme(); applyI18n(); render(); renderSelfBanner();
        return showSettings();
      case 'toggle-check':
        settings.checkOnStart = !settings.checkOnStart;
        saveSettings();
        return el.classList.toggle('on', settings.checkOnStart);
      case 'check-self': {
        await checkSelf(true);
        const r = S.launcherRel;
        if (!r || cmpVer(r.version, S.info.version) <= 0) toast(t('sSelfLatest'), 'info');
        return;
      }
      default:
        if (window.STKAdmin && typeof act === 'string' && act.startsWith('admin-')) return window.STKAdmin.action(act, el, a);
    }
  });

  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') { closeMenu(); closeModal(); }
    if (ev.key === 'F5') { ev.preventDefault(); load(true); }
    if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === 'f') { ev.preventDefault(); $('#search').focus(); }
  });
  $('main').addEventListener('scroll', closeMenu);
  window.addEventListener('resize', closeMenu);
  // Sem menu de contexto do browser dentro da app.
  document.addEventListener('contextmenu', (ev) => { if (IS_TAURI && ev.target.tagName !== 'INPUT') ev.preventDefault(); });

  $('#search').addEventListener('input', render);
  $('#sort').addEventListener('change', (e) => { settings.sort = e.target.value; saveSettings(); render(); });
  $('#view-grid').addEventListener('click', () => setView('grid'));
  $('#view-list').addEventListener('click', () => setView('list'));
  $('#btn-refresh').addEventListener('click', () => load(true));
  $('#btn-settings').addEventListener('click', showSettings);
  $('#foot-github').addEventListener('click', () => call('open_url', { url: 'https://github.com/sharillas' }).catch(() => {}));

  function setView(v) {
    settings.view = v;
    saveSettings();
    $('#view-grid').classList.toggle('active', v === 'grid');
    $('#view-list').classList.toggle('active', v === 'list');
    render();
  }

  if (IS_TAURI) {
    const win = TAURI.window.getCurrentWindow();
    $('#btn-min').addEventListener('click', () => win.minimize());
    $('#btn-max').addEventListener('click', () => win.toggleMaximize());
    $('#btn-close').addEventListener('click', () => win.close());
  } else {
    $$('.tb-btn.win').forEach((b) => b.classList.add('hidden'));
  }

  onProgress((ev) => {
    const p = ev.payload;
    if (!p || !p.id) return;
    if (p.id === 'smarttoolkit') return;
    if (p.phase === 'done') return;
    if (S.busy[p.id]) {
      S.busy[p.id] = p;
      renderSoon();
    }
  });

  setInterval(renderStatus, 30000);

  // ------------------------------------------------------------ separadores
  function setTab(name) {
    if (name === 'github' && !S.adminLogged) return;
    S.tab = name;
    $$('.tab').forEach((b) => b.classList.toggle('active', b.dataset.tab === name));
    if ((name === 'github' || name === 'forks') && S.catalog && !S.reposLoaded) loadRepos(false);
    closeMenu();
    $('main').scrollTop = 0;
    render();
  }
  $$('.tab').forEach((b) => b.addEventListener('click', () => setTab(b.dataset.tab)));

  // Area de ADMIN: so presente no build de administracao (admin.js carregado
  // a parte). No Hub distribuido este hook nao existe e nada de admin corre.
  if (window.__STKAdminInit) {
    window.__STKAdminInit({
      S, $, $$, t, esc, errMsg, call, toast, render, modal, closeModal,
      settings, saveSettings, allEntries, fullName, loc, repoData,
      entryOverrides, sha256hex, exportConfig, loadRepos, mock
    });
  }

  // ------------------------------------------------------------ arranque
  (async () => {
    applyTheme();
    applyI18n();
    $('#sort').value = settings.sort;
    setView(settings.view);
    try { S.info = await call('app_info'); } catch (_) { /* fica o valor por omissão */ }
    if (S.info.admin) {
      try { S.adminCfg = await call('get_admin'); } catch (_) { /* sem credenciais ainda */ }
      try { S.hasToken = !!(await call('get_github_token')); } catch (_) { /* sem token */ }
    }
    await load(settings.checkOnStart);
  })();
})();
