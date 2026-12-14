(() => {
  'use strict';

  const post = (msg) => {
    if (window.chrome && window.chrome.webview) {
      window.chrome.webview.postMessage(msg);
    }
  };

  const state = {
    theme: { look: 'system', is_dark: false, high_contrast: false, reduce_motion: false, battery_saver: false },
    settings: {
      look: 'system',
      tab_layout: 'side',
      sidebar_open: true,
      sidebar_width: 232,
      compact_top_bar: false,
      always_show_address_bar: false,
      search_engine: 'google',
      custom_search_template: '',
      shield_enabled: true,
      sleep_pace: 'normal',
      reduce_animations: false,
    },
    workspaces: [],
    activeWorkspaceId: 'personal',
    tabs: [],
    activeTabId: null,
    bookmarks: [],
    bookmarkSources: [],
    extensions: [],
    history: [],
    downloads: [],
    customFilters: '',
    portableMode: false,
    alwaysOnTop: false,
    isMaximized: false,
    paletteItems: [],
    paletteIdx: 0,
    activePanel: null,
    siteInfo: null,
    peek: { open: false, url: '', title: '' },
    dragTabId: null,
  };

  const $ = (id) => document.getElementById(id);

  function currentWorkspace() {
    return state.workspaces.find((w) => w.id === state.activeWorkspaceId) || state.workspaces[0] || null;
  }

  function activeTab() {
    return state.tabs.find((t) => t.id === state.activeTabId) || null;
  }

  function hasOpenOverlay() {
    return (
      !$('palette-overlay').classList.contains('hidden') ||
      !$('sitecard-overlay').classList.contains('hidden') ||
      !$('panel-overlay').classList.contains('hidden') ||
      state.peek.open
    );
  }

  function syncOverlayVisibilityToHost() {
    post({ type: 'set_overlay_active', active: hasOpenOverlay() });
  }

  function applyTheme() {
    const root = document.documentElement;
    root.setAttribute('data-theme', state.theme.is_dark ? 'dark' : 'light');
    root.setAttribute('data-glass', state.settings.glass_mode ? 'true' : 'false');
    root.setAttribute('data-contrast', state.theme.high_contrast ? 'high' : 'normal');
    root.setAttribute('data-motion', (state.theme.reduce_motion || state.settings.reduce_animations) ? 'reduced' : 'normal');
    root.setAttribute('data-battery', state.theme.battery_saver ? 'true' : 'false');
    root.setAttribute('data-layout', state.settings.tab_layout === 'top' ? 'top' : 'side');
    root.setAttribute('data-sidebar', state.settings.sidebar_open ? 'open' : 'collapsed');
    root.setAttribute('data-compact-top', state.settings.compact_top_bar ? 'true' : 'false');

    const fontName = (state.settings.ui_font || 'Google Sans').replace(/["';{}\r\n]/g, '').trim() || 'Google Sans';
    root.style.setProperty('--font-ui', `"${fontName}", "Google Sans", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`);

    const w = Math.max(56, Math.min(440, state.settings.sidebar_width || 232));
    root.style.setProperty('--sidebar-width', `${w}px`);
    root.setAttribute('data-narrow', w < 96 ? 'true' : 'false');

    const ws = currentWorkspace();
    root.setAttribute('data-ws-color', ws ? ws.color : 'none');

    $('stage-unfold-btn').classList.toggle('hidden', state.settings.sidebar_open);
    $('inline-address-bar').classList.toggle('hidden', !state.settings.always_show_address_bar);
    document.querySelectorAll('.pin-top-btn').forEach((btn) => {
      btn.classList.toggle('active', state.alwaysOnTop);
    });
  }

  function makeTabMark(tab) {
    const mark = document.createElement('span');
    mark.className = 'tab-mark';
    if (tab.favicon && (tab.favicon.startsWith('http') || tab.favicon.startsWith('data:image/'))) {
      const img = document.createElement('img');
      img.src = tab.favicon;
      img.alt = '';
      img.onerror = () => {
        mark.textContent = initialLetter(tab);
      };
      mark.appendChild(img);
    } else {
      mark.textContent = initialLetter(tab);
    }
    return mark;
  }

  const SIMPLE_BRANDS = {
    'youtube.com': 'YouTube',
    'music.youtube.com': 'YouTube Music',
    'github.com': 'GitHub',
    'gitlab.com': 'GitLab',
    'google.com': 'Google',
    'mail.google.com': 'Gmail',
    'docs.google.com': 'Google Docs',
    'drive.google.com': 'Google Drive',
    'duckduckgo.com': 'DuckDuckGo',
    'chatgpt.com': 'ChatGPT',
    'chat.openai.com': 'ChatGPT',
    'x.com': 'X',
    'twitter.com': 'X',
    'reddit.com': 'Reddit',
    'linkedin.com': 'LinkedIn',
    'whatsapp.com': 'WhatsApp',
    'web.whatsapp.com': 'WhatsApp',
    'instagram.com': 'Instagram',
    'tiktok.com': 'TikTok',
    'spotify.com': 'Spotify',
    'open.spotify.com': 'Spotify',
    'soundcloud.com': 'SoundCloud',
    'netflix.com': 'Netflix',
    'wikipedia.org': 'Wikipedia',
    'stackoverflow.com': 'Stack Overflow',
    'npmjs.com': 'npm',
    'crates.io': 'crates.io',
    'localhost': 'Localhost',
  };

  function tabDisplayTitle(tab) {
    if (!tab) return 'New Tab';
    if (tab.custom_name) return tab.custom_name;
    if (tab.url === 'proton://newtab' || tab.url === 'about:blank') return 'New Tab';
    if (!state.settings.simple_tab_titles) return tab.title || tab.url || 'New Tab';
    try {
      const host = new URL(tab.url).hostname.toLowerCase().replace(/^(www|m|mobile)\./, '');
      if (SIMPLE_BRANDS[host]) return SIMPLE_BRANDS[host];
      const parts = host.split('.');
      if (parts.length >= 2) {
        const tail2 = parts.slice(-2).join('.');
        if (SIMPLE_BRANDS[tail2]) return SIMPLE_BRANDS[tail2];
        const core = parts.length >= 3 && parts[parts.length - 2].length <= 3 ? parts[parts.length - 3] : parts[parts.length - 2];
        return core.charAt(0).toUpperCase() + core.slice(1);
      }
      return host.charAt(0).toUpperCase() + host.slice(1);
    } catch (_) {
      return tab.title || 'New Tab';
    }
  }

  function initialLetter(tab) {
    const label = (tab.custom_name || tab.title || tab.url || 'P').trim();
    const ch = label.charAt(0).toUpperCase();
    return ch || 'P';
  }

  function renderWorkspaces() {
    const ws = currentWorkspace();
    const label = ws ? ws.name : 'Personal';
    const hasMultiple = state.workspaces.length > 1;
    const sideBtn = $('side-workspace-btn');
    const topBtn = $('top-workspace-btn');
    sideBtn.textContent = label;
    topBtn.textContent = label;
    sideBtn.classList.toggle('hidden', !hasMultiple);
    topBtn.classList.toggle('hidden', !hasMultiple);

    const dots = $('workspace-dots');
    dots.textContent = '';
    dots.classList.toggle('hidden', !hasMultiple);
    if (hasMultiple) {
      for (const w of state.workspaces) {
        const btn = document.createElement('button');
        btn.className = 'ws-dot' + (w.id === state.activeWorkspaceId ? ' active' : '');
        btn.title = w.name;
        btn.addEventListener('click', () => post({ type: 'switch_workspace', id: w.id }));
        dots.appendChild(btn);
      }
    }
  }

  function renderPinnedTabs() {
    const pinned = state.tabs.filter((t) => t.pinned);
    const sidePins = $('side-pins');
    const topPins = $('topbar-pins');
    sidePins.textContent = '';
    topPins.textContent = '';

    for (const tab of pinned) {
      for (const container of [sidePins, topPins]) {
        const btn = document.createElement('button');
        btn.className = 'pin-square' +
          (tab.id === state.activeTabId ? ' active' : '') +
          (tab.status === 'sleeping' ? ' sleeping' : '');
        btn.title = `${tab.custom_name || tab.title}${tab.is_playing_audio ? ' (Audio)' : ''}`;
        btn.appendChild(makeTabMark(tab));
        btn.addEventListener('click', () => post({ type: 'activate_tab', id: tab.id }));
        btn.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          post({ type: 'pin_tab', id: tab.id, pinned: false });
        });
        container.appendChild(btn);
      }
    }
  }

  const ROW_HEIGHT = 34;

  function renderSidebarTabs() {
    const scroll = $('side-tabs-scroll');
    const spacer = $('side-tabs-spacer');
    const win = $('side-tabs-window');
    const normalTabs = state.tabs.filter((t) => !t.pinned);
    const ws = currentWorkspace();
    const split = ws && ws.split ? ws.split : null;

    spacer.style.height = `${normalTabs.length * ROW_HEIGHT}px`;
    const viewHeight = scroll.clientHeight || 500;
    const scrollTop = scroll.scrollTop || 0;
    const startIdx = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - 4);
    const endIdx = Math.min(normalTabs.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + 4);

    win.style.transform = `translateY(${startIdx * ROW_HEIGHT}px)`;
    win.textContent = '';

    for (let i = startIdx; i < endIdx; i++) {
      const tab = normalTabs[i];
      const row = document.createElement('div');
      const isSplitPane = split && (split.primary_tab === tab.id || split.secondary_tab === tab.id);
      row.className = 'tab-row' +
        (tab.id === state.activeTabId || (split && split.focused_tab === tab.id) ? ' active' : '') +
        (tab.status === 'sleeping' ? ' sleeping' : '');
      row.draggable = true;
      row.dataset.tabId = String(tab.id);
      row.title = tab.title ? `${tab.title}\n${tab.url}` : tab.url;

      row.appendChild(makeTabMark(tab));

      const titleEl = document.createElement('span');
      titleEl.className = 'tab-title';
      titleEl.textContent = tabDisplayTitle(tab);
      row.appendChild(titleEl);

      const badges = document.createElement('span');
      badges.className = 'tab-badges';
      if (tab.is_private) {
        const b = document.createElement('span');
        b.className = 'tab-badge';
        b.textContent = 'Priv';
        badges.appendChild(b);
      }
      if (isSplitPane) {
        const b = document.createElement('span');
        b.className = 'tab-badge';
        b.textContent = 'Split';
        badges.appendChild(b);
      }
      if (tab.is_playing_audio || tab.is_muted) {
        const sp = document.createElement('button');
        sp.className = 'tab-badge';
        sp.style.border = '0';
        sp.style.cursor = 'pointer';
        sp.textContent = tab.is_muted ? 'Muted' : 'Audio';
        sp.addEventListener('click', (e) => {
          e.stopPropagation();
          post({ type: 'toggle_mute_tab', id: tab.id });
        });
        badges.appendChild(sp);
      }
      if (tab.keep_awake) {
        const b = document.createElement('span');
        b.className = 'tab-badge';
        b.textContent = 'Awake';
        badges.appendChild(b);
      }
      row.appendChild(badges);

      const closeBtn = document.createElement('button');
      closeBtn.className = 'tab-close';
      closeBtn.textContent = '\u2715';
      closeBtn.title = 'Close Tab (Ctrl+W)';
      closeBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        post({ type: 'close_tab', id: tab.id });
      });
      row.appendChild(closeBtn);

      row.addEventListener('click', (e) => {
        if (e.altKey) {
          post({ type: 'toggle_split', tab_a: state.activeTabId, tab_b: tab.id, orientation: 'horizontal' });
        } else {
          post({ type: 'activate_tab', id: tab.id });
        }
      });

      row.addEventListener('auxclick', (e) => {
        if (e.button === 1) {
          e.preventDefault();
          post({ type: 'close_tab', id: tab.id });
        }
      });

      row.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        post({ type: 'pin_tab', id: tab.id, pinned: !tab.pinned });
      });

      row.addEventListener('dragstart', () => {
        state.dragTabId = tab.id;
      });
      row.addEventListener('dragover', (e) => {
        e.preventDefault();
        row.classList.add('drag-over');
      });
      row.addEventListener('dragleave', () => {
        row.classList.remove('drag-over');
      });
      row.addEventListener('drop', (e) => {
        e.preventDefault();
        row.classList.remove('drag-over');
        if (state.dragTabId && state.dragTabId !== tab.id) {
          if (e.shiftKey || e.altKey) {
            post({ type: 'toggle_split', tab_a: tab.id, tab_b: state.dragTabId, orientation: 'horizontal' });
          } else {
            const targetIdx = state.tabs.findIndex((t) => t.id === tab.id);
            if (targetIdx >= 0) post({ type: 'move_tab', id: state.dragTabId, index: targetIdx });
          }
        }
        state.dragTabId = null;
      });

      win.appendChild(row);
    }
  }

  function renderTopTabs() {
    const container = $('topbar-tabs');
    container.textContent = '';
    for (const tab of state.tabs.filter((t) => !t.pinned)) {
      const pill = document.createElement('div');
      pill.className = 'topbar-tab' +
        (tab.id === state.activeTabId ? ' active' : '') +
        (tab.status === 'sleeping' ? ' sleeping' : '');
      pill.title = tab.title ? `${tab.title}\n${tab.url}` : tab.url;
      pill.appendChild(makeTabMark(tab));
      const t = document.createElement('span');
      t.className = 'tab-title';
      t.textContent = tabDisplayTitle(tab);
      pill.appendChild(t);

      const close = document.createElement('button');
      close.className = 'tab-close';
      close.textContent = '\u2715';
      close.addEventListener('click', (e) => {
        e.stopPropagation();
        post({ type: 'close_tab', id: tab.id });
      });
      pill.appendChild(close);
      pill.addEventListener('click', () => post({ type: 'activate_tab', id: tab.id }));
      container.appendChild(pill);
    }
  }

  function renderStageMeta() {
    const tab = activeTab();
    const ws = currentWorkspace();
    const split = ws && ws.split ? ws.split : null;

    const isNewTab = !tab || tab.url === 'proton://newtab' || tab.url === 'about:blank';
    const showBackdrop = !isNewTab && hasOpenOverlay();

    $('newtab-view').classList.toggle('hidden', !isNewTab || hasOpenOverlay());
    $('page-backdrop').classList.toggle('hidden', !showBackdrop);

    if (tab) {
      $('loading-line').classList.toggle('hidden', !tab.is_loading);
      const secClass = `sec-dot ${tab.is_secure ? 'safe' : 'unsafe'}`;
      $('side-sec-dot').className = secClass;
      $('inline-sec-dot').className = secClass;

      const label = isNewTab ? 'Search or enter address' : tabDisplayTitle(tab);
      $('side-address-text').textContent = label;
      $('side-shield-badge').textContent = tab.blocked_count > 0 ? `${tab.blocked_count}` : '';
      $('inline-shield-pill').textContent = tab.blocked_count > 0 ? `${tab.blocked_count} blocked` : '';
      if (document.activeElement !== $('inline-url-input')) {
        $('inline-url-input').value = isNewTab ? '' : tab.url;
      }

      $('backdrop-title').textContent = tab.title || 'Proton';
      $('backdrop-url').textContent = tab.url;
    }

    if (isNewTab) {
      const wsName = ws ? ws.name : 'Personal';
      const priv = tab && tab.is_private ? ' · Private Tab' : '';
      const mode = state.portableMode ? ' · Portable' : '';
      $('newtab-badge').textContent = `${wsName}${priv}${mode}`;
      renderNewTabTiles();
    }

    $('split-mini-controls').classList.toggle('hidden', !split);
    const divider = $('split-divider');
    if (split && !hasOpenOverlay()) {
      divider.classList.remove('hidden');
      divider.classList.toggle('horizontal', split.orientation === 'horizontal');
      divider.classList.toggle('vertical', split.orientation === 'vertical');
      if (split.orientation === 'horizontal') {
        divider.style.left = `calc(${(split.ratio * 100).toFixed(2)}% - 4px)`;
        divider.style.top = '0';
      } else {
        divider.style.top = `calc(${(split.ratio * 100).toFixed(2)}% - 4px)`;
        divider.style.left = '0';
      }
    } else {
      divider.classList.add('hidden');
    }
  }

  function renderNewTabTiles() {
    const container = $('newtab-tiles');
    container.textContent = '';
    const sites = collectFlatBookmarks(state.bookmarks).slice(0, 6);
    for (const bm of sites) {
      const btn = document.createElement('button');
      btn.className = 'tile-chip';
      btn.textContent = bm.title || bm.url;
      btn.addEventListener('click', () => post({ type: 'navigate', query: bm.url, new_tab: false }));
      container.appendChild(btn);
    }
  }

  function collectFlatBookmarks(nodes, out = []) {
    for (const n of nodes || []) {
      if (n.url) out.push(n);
      if (n.children) collectFlatBookmarks(n.children, out);
    }
    return out;
  }

  function renderAllTabsAndStage() {
    renderWorkspaces();
    renderPinnedTabs();
    renderSidebarTabs();
    renderTopTabs();
    renderStageMeta();
  }

  function openPalette(prefill) {
    closeOverlays(false);
    $('palette-overlay').classList.remove('hidden');
    const input = $('palette-input');
    input.value = prefill || '';
    input.focus();
    input.select();
    state.paletteIdx = 0;
    post({ type: 'query_palette', query: input.value });
    syncOverlayVisibilityToHost();
    renderStageMeta();
  }

  function renderPalette() {
    const list = $('palette-results');
    list.textContent = '';
    state.paletteItems.forEach((item, idx) => {
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'palette-row' + (idx === state.paletteIdx ? ' selected' : '');
      const main = document.createElement('div');
      main.className = 'palette-row-main';
      const title = document.createElement('span');
      title.className = 'palette-row-title';
      title.textContent = item.title;
      const sub = document.createElement('span');
      sub.className = 'palette-row-sub';
      sub.textContent = item.subtitle;
      main.appendChild(title);
      main.appendChild(sub);

      const kind = document.createElement('span');
      kind.className = 'palette-row-kind';
      kind.textContent = item.shortcut || item.kind.replace('_', ' ');

      row.appendChild(main);
      row.appendChild(kind);
      row.addEventListener('click', () => {
        post({ type: 'execute_action', action: item.action });
        closeOverlays();
      });
      list.appendChild(row);
    });
  }

  function openSiteCard() {
    closeOverlays(false);
    $('sitecard-overlay').classList.remove('hidden');
    const tab = activeTab();
    const info = state.siteInfo;
    $('sitecard-host').textContent = (info && info.host) || (tab ? tab.title : 'Current Page');
    const secEl = $('sitecard-security');
    const secure = tab ? tab.is_secure : true;
    const blocked = info ? info.blocked_count : (tab ? tab.blocked_count : 0);
    secEl.className = 'modal-subtitle ' + (secure ? 'safe' : 'unsafe');
    secEl.textContent = `${secure ? 'HTTPS Encrypted' : 'Not Secure (Plain HTTP)'} · ${blocked} trackers blocked`;

    $('sc-shield-state').textContent = info && info.shield_paused ? 'Paused' : (state.settings.shield_enabled ? 'On' : 'Off');
    $('sc-awake-state').textContent = tab && tab.keep_awake ? 'On' : 'Off';

    const list = $('sc-veil-list');
    list.textContent = '';
    const veils = (info && info.veils) || [];
    if (veils.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'setting-desc';
      empty.textContent = 'No hidden elements on this site. Press Ctrl+Shift+H to pick one.';
      list.appendChild(empty);
    } else {
      for (const v of veils) {
        const row = document.createElement('div');
        row.className = 'veil-item';
        const lbl = document.createElement('span');
        lbl.textContent = `${v.label}${v.note ? ' (' + v.note + ')' : ''}`;
        const btn = document.createElement('button');
        btn.className = 'link-btn';
        btn.textContent = 'Restore';
        btn.addEventListener('click', () => {
          if (info && info.host) post({ type: 'restore_veil', host: info.host, selector: v.selector });
        });
        row.appendChild(lbl);
        row.appendChild(btn);
        list.appendChild(row);
      }
    }
    syncOverlayVisibilityToHost();
    renderStageMeta();
  }

  function openPanel(name) {
    closeOverlays(false);
    state.activePanel = name;
    $('panel-overlay').classList.remove('hidden');
    document.querySelectorAll('.panel-tab').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.panel === name);
    });
    if (name === 'history') {
      post({ type: 'query_history', query: '' });
    } else if (name === 'extensions') {
      post({ type: 'refresh_extensions' });
    }
    renderPanelContent();
    syncOverlayVisibilityToHost();
    renderStageMeta();
  }

  function renderPanelContent() {
    const root = $('panel-content');
    root.textContent = '';
    const panel = state.activePanel;
    if (panel === 'bookmarks') {
      const topRow = document.createElement('div');
      topRow.className = 'setting-row';
      const search = document.createElement('input');
      search.className = 'panel-search';
      search.placeholder = 'Search bookmarks...';
      const expBtn = document.createElement('button');
      expBtn.className = 'chip-btn';
      expBtn.textContent = 'Export HTML';
      expBtn.addEventListener('click', () => post({ type: 'export_bookmarks_html' }));
      topRow.appendChild(search);
      topRow.appendChild(expBtn);
      root.appendChild(topRow);

      const listEl = document.createElement('div');
      listEl.style.display = 'flex';
      listEl.style.flexDirection = 'column';
      listEl.style.gap = '6px';
      root.appendChild(listEl);

      const draw = () => {
        const q = search.value.trim().toLowerCase();
        listEl.textContent = '';
        const flat = collectFlatBookmarks(state.bookmarks).filter(
          (b) => !q || b.title.toLowerCase().includes(q) || b.url.toLowerCase().includes(q)
        );
        if (flat.length === 0) {
          const empty = document.createElement('div');
          empty.className = 'setting-desc';
          empty.textContent = 'No bookmarks yet. Press Ctrl+Shift+B or click the Bookmark icon to save a page.';
          listEl.appendChild(empty);
          return;
        }
        for (const bm of flat) {
          const item = document.createElement('div');
          item.className = 'list-item';
          const main = document.createElement('div');
          main.className = 'list-item-main';
          const t = document.createElement('span');
          t.className = 'list-item-title';
          t.textContent = bm.title;
          const u = document.createElement('span');
          u.className = 'list-item-sub';
          u.textContent = bm.url;
          main.appendChild(t);
          main.appendChild(u);
          main.addEventListener('click', () => {
            post({ type: 'navigate', query: bm.url, new_tab: true });
            closeOverlays();
          });
          const del = document.createElement('button');
          del.className = 'chip-btn';
          del.textContent = 'Remove';
          del.addEventListener('click', () => post({ type: 'remove_bookmark', id: bm.id }));
          item.appendChild(main);
          item.appendChild(del);
          listEl.appendChild(item);
        }
      };
      if (state.bookmarkSources && state.bookmarkSources.length > 0) {
        const importRow = document.createElement('div');
        importRow.className = 'setting-row';
        importRow.style.flexWrap = 'wrap';
        const lbl = document.createElement('span');
        lbl.className = 'setting-desc';
        lbl.textContent = 'Import / Sync from installed browsers:';
        importRow.appendChild(lbl);
        const btnWrap = document.createElement('div');
        btnWrap.style.display = 'flex';
        btnWrap.style.gap = '6px';
        btnWrap.style.flexWrap = 'wrap';
        for (const src of state.bookmarkSources) {
          const b = document.createElement('button');
          b.className = 'chip-btn';
          b.textContent = `${src.browser} (${src.bookmark_count})`;
          b.title = `Import bookmarks from ${src.browser} (${src.profile})`;
          b.addEventListener('click', () => post({ type: 'import_browser_bookmarks', source_id: src.id }));
          btnWrap.appendChild(b);
        }
        importRow.appendChild(btnWrap);
        root.insertBefore(importRow, listEl);
      }
      search.addEventListener('input', draw);
      draw();
    } else if (panel === 'history') {
      const topRow = document.createElement('div');
      topRow.className = 'setting-row';
      const search = document.createElement('input');
      search.className = 'panel-search';
      search.placeholder = 'Search history...';
      search.addEventListener('input', () => post({ type: 'query_history', query: search.value }));
      const clearBtn = document.createElement('button');
      clearBtn.className = 'chip-btn';
      clearBtn.textContent = 'Clear 24h';
      clearBtn.addEventListener('click', () => post({ type: 'clear_history', range: '24h' }));
      const clearAllBtn = document.createElement('button');
      clearAllBtn.className = 'chip-btn';
      clearAllBtn.textContent = 'Clear All';
      clearAllBtn.addEventListener('click', () => post({ type: 'clear_history', range: 'all' }));
      topRow.appendChild(search);
      topRow.appendChild(clearBtn);
      topRow.appendChild(clearAllBtn);
      root.appendChild(topRow);

      for (const h of state.history) {
        const item = document.createElement('div');
        item.className = 'list-item';
        const main = document.createElement('div');
        main.className = 'list-item-main';
        const t = document.createElement('span');
        t.className = 'list-item-title';
        t.textContent = h.title;
        const u = document.createElement('span');
        u.className = 'list-item-sub';
        u.textContent = `${h.url} · ${h.visit_count} visits`;
        main.appendChild(t);
        main.appendChild(u);
        main.addEventListener('click', () => {
          post({ type: 'navigate', query: h.url, new_tab: true });
          closeOverlays();
        });
        item.appendChild(main);
        root.appendChild(item);
      }
      if (state.history.length === 0) {
        const empty = document.createElement('div');
        empty.className = 'setting-desc';
        empty.textContent = 'History is empty.';
        root.appendChild(empty);
      }
    } else if (panel === 'downloads') {
      if (state.downloads.length === 0) {
        const empty = document.createElement('div');
        empty.className = 'setting-desc';
        empty.textContent = 'No downloads in this session.';
        root.appendChild(empty);
        return;
      }
      for (const d of state.downloads) {
        const item = document.createElement('div');
        item.className = 'list-item';
        const main = document.createElement('div');
        main.className = 'list-item-main';
        const t = document.createElement('span');
        t.className = 'list-item-title';
        t.textContent = d.filename;
        const u = document.createElement('span');
        u.className = 'list-item-sub';
        const mb = (d.bytes_received / (1024 * 1024)).toFixed(2);
        u.textContent = `${d.state} · ${mb} MB · ${d.save_path}`;
        main.appendChild(t);
        main.appendChild(u);
        const openBtn = document.createElement('button');
        openBtn.className = 'chip-btn';
        openBtn.textContent = 'Open Folder';
        openBtn.addEventListener('click', () => post({ type: 'open_download_folder', path: d.save_path }));
        item.appendChild(main);
        item.appendChild(openBtn);
        root.appendChild(item);
      }
    } else if (panel === 'extensions') {
      renderExtensionsPanel(root);
    } else if (panel === 'settings') {
      renderSettingsPanel(root);
    }
  }

  function renderExtensionsPanel(root) {
    const gExt = document.createElement('div');
    gExt.className = 'setting-group';
    const extHead = document.createElement('div');
    extHead.className = 'setting-title';
    extHead.textContent = 'proton://extensions — Browser Extensions (Unpacked Chrome / Edge)';
    const extSub = document.createElement('div');
    extSub.className = 'setting-desc';
    extSub.textContent = 'Load unpacked MV2/MV3 extension folders containing manifest.json, or place them inside Proton extensions folder.';
    gExt.appendChild(extHead);
    gExt.appendChild(extSub);

    const loadRow = document.createElement('div');
    loadRow.className = 'setting-row';
    const extPathIn = document.createElement('input');
    extPathIn.className = 'text-input';
    extPathIn.style.flex = '1';
    extPathIn.placeholder = 'Paste unpacked extension folder path (with manifest.json)...';
    const loadExtBtn = document.createElement('button');
    loadExtBtn.className = 'chip-btn primary';
    loadExtBtn.textContent = 'Load Unpacked';
    loadExtBtn.addEventListener('click', () => {
      if (extPathIn.value.trim()) {
        post({ type: 'load_extension', folder_path: extPathIn.value.trim() });
        extPathIn.value = '';
      }
    });
    const refreshExtBtn = document.createElement('button');
    refreshExtBtn.className = 'chip-btn';
    refreshExtBtn.textContent = 'Refresh';
    refreshExtBtn.addEventListener('click', () => post({ type: 'refresh_extensions' }));
    loadRow.appendChild(extPathIn);
    loadRow.appendChild(loadExtBtn);
    loadRow.appendChild(refreshExtBtn);
    gExt.appendChild(loadRow);

    if (!state.extensions || state.extensions.length === 0) {
      const noneExt = document.createElement('div');
      noneExt.className = 'setting-desc';
      noneExt.textContent = 'No extensions loaded yet.';
      gExt.appendChild(noneExt);
    } else {
      for (const ext of state.extensions) {
        const erow = document.createElement('div');
        erow.className = 'setting-row';
        const info = document.createElement('div');
        const nm = document.createElement('div');
        nm.className = 'setting-title';
        nm.textContent = ext.name;
        const idEl = document.createElement('div');
        idEl.className = 'setting-desc';
        idEl.textContent = `ID: ${ext.id}`;
        info.appendChild(nm);
        info.appendChild(idEl);

        const actions = document.createElement('div');
        actions.style.display = 'flex';
        actions.style.alignItems = 'center';
        actions.style.gap = '8px';
        const sw = document.createElement('button');
        sw.type = 'button';
        sw.className = 'toggle-switch';
        sw.setAttribute('role', 'switch');
        sw.setAttribute('aria-checked', ext.enabled ? 'true' : 'false');
        sw.addEventListener('click', () => post({ type: 'toggle_extension', id: ext.id, enabled: !ext.enabled }));
        const rem = document.createElement('button');
        rem.className = 'chip-btn';
        rem.textContent = 'Remove';
        rem.addEventListener('click', () => post({ type: 'remove_extension', id: ext.id }));
        actions.appendChild(sw);
        actions.appendChild(rem);
        erow.appendChild(info);
        erow.appendChild(actions);
        gExt.appendChild(erow);
      }
    }
    root.appendChild(gExt);
  }

  function renderSettingsPanel(root) {
    // Appearance Group
    const gApp = document.createElement('div');
    gApp.className = 'setting-group';
    gApp.appendChild(makeSelectRow('Appearance', 'Light, Dark, or follow Windows', ['system', 'light', 'dark'], state.settings.look, (val) => {
      post({ type: 'update_settings', look: val });
    }));
    gApp.appendChild(makeToggleRow('Liquid Glass Mode (Acrylic)', 'Translucent frosted glass revealing background apps behind Proton', Boolean(state.settings.glass_mode), (val) => {
      post({ type: 'update_settings', glass_mode: val });
    }));
    gApp.appendChild(makeToggleRow('Simple Tab Titles', 'Show concise site names like YouTube or GitHub instead of full page titles', Boolean(state.settings.simple_tab_titles), (val) => {
      post({ type: 'update_settings', simple_tab_titles: val });
    }));
    const fontPresets = ['Google Sans', 'Segoe UI Variable Text', 'Segoe UI', 'Inter', 'Cascadia Code', 'Consolas', 'Georgia'];
    const curFont = (state.settings.ui_font || 'Google Sans').trim();
    const fontOptions = fontPresets.includes(curFont) ? fontPresets : [curFont, ...fontPresets];
    gApp.appendChild(makeSelectRow('UI Font Preset', 'Choose a built-in or system font for Proton UI', fontOptions, curFont, (val) => {
      post({ type: 'update_settings', ui_font: val });
    }));
    const customFontRow = document.createElement('div');
    customFontRow.className = 'setting-row';
    const customFontIn = document.createElement('input');
    customFontIn.className = 'text-input';
    customFontIn.style.flex = '1';
    customFontIn.placeholder = 'Custom Windows font name (e.g. Poppins, JetBrains Mono)...';
    customFontIn.value = curFont;
    const applyFontBtn = document.createElement('button');
    applyFontBtn.className = 'chip-btn primary';
    applyFontBtn.textContent = 'Apply Font';
    applyFontBtn.addEventListener('click', () => {
      post({ type: 'update_settings', ui_font: customFontIn.value.trim() || 'Google Sans' });
    });
    const resetFontBtn = document.createElement('button');
    resetFontBtn.className = 'chip-btn';
    resetFontBtn.textContent = 'Reset';
    resetFontBtn.addEventListener('click', () => {
      customFontIn.value = 'Google Sans';
      post({ type: 'update_settings', ui_font: 'Google Sans' });
    });
    customFontRow.appendChild(customFontIn);
    customFontRow.appendChild(applyFontBtn);
    customFontRow.appendChild(resetFontBtn);
    gApp.appendChild(customFontRow);
    gApp.appendChild(makeToggleRow('Top Tab Bar', 'Move tabs from the left sidebar to the top bar (Ctrl+Shift+S)', state.settings.tab_layout === 'top', (val) => {
      post({ type: 'update_settings', tab_layout: val ? 'top' : 'side' });
    }));
    gApp.appendChild(makeToggleRow('Always Show Address Bar', 'Display a compact URL field above the page', state.settings.always_show_address_bar, (val) => {
      post({ type: 'update_settings', always_show_address_bar: val });
    }));
    gApp.appendChild(makeToggleRow('Compact Top Tab Strip', 'Use 36px strip height in Top Tab mode', state.settings.compact_top_bar, (val) => {
      post({ type: 'update_settings', compact_top_bar: val });
    }));
    gApp.appendChild(makeToggleRow('Reduce Animations', 'Make UI transitions immediate', state.settings.reduce_animations, (val) => {
      post({ type: 'update_settings', reduce_animations: val });
    }));
    root.appendChild(gApp);

    // Search & Memory Group
    const gNav = document.createElement('div');
    gNav.className = 'setting-group';
    gNav.appendChild(makeSelectRow(
      'Search Engine',
      'Used when typing words in the one-field bar (DuckDuckGo/Brave avoid Google CAPTCHA checks)',
      ['google', 'duckduckgo', 'bing', 'brave', 'kagi', 'startpage', 'ecosia', 'qwant', 'custom'],
      state.settings.search_engine,
      (val) => post({ type: 'update_settings', search_engine: val })
    ));
    if (state.settings.search_engine === 'custom') {
      const tplRow = document.createElement('div');
      tplRow.className = 'setting-row';
      const tplIn = document.createElement('input');
      tplIn.className = 'text-input';
      tplIn.style.flex = '1';
      tplIn.placeholder = 'https://example.com/search?q=%s';
      tplIn.value = state.settings.custom_search_template || '';
      const tplSave = document.createElement('button');
      tplSave.className = 'chip-btn primary';
      tplSave.textContent = 'Save URL';
      tplSave.addEventListener('click', () => {
        post({ type: 'update_settings', custom_search_template: tplIn.value });
      });
      tplRow.appendChild(tplIn);
      tplRow.appendChild(tplSave);
      gNav.appendChild(tplRow);
    }
    gNav.appendChild(makeSelectRow(
      'Sleep Inactive Tabs',
      'Frees WebView2 renderer RAM automatically',
      ['sooner', 'normal', 'later', 'never'],
      state.settings.sleep_pace,
      (val) => post({ type: 'update_settings', sleep_pace: val })
    ));
    root.appendChild(gNav);

    // Bookmarks Import & Local Chrome Sync Group
    const gBm = document.createElement('div');
    gBm.className = 'setting-group';
    gBm.appendChild(makeToggleRow(
      'Auto-Sync Local Chrome Bookmarks',
      'Merge new bookmarks from local Google Chrome profiles on startup',
      Boolean(state.settings.chrome_bookmark_sync),
      (val) => post({ type: 'update_settings', chrome_bookmark_sync: val })
    ));
    const syncRow = document.createElement('div');
    syncRow.className = 'setting-row';
    syncRow.style.flexWrap = 'wrap';
    const syncDesc = document.createElement('div');
    syncDesc.className = 'setting-desc';
    syncDesc.textContent = (state.bookmarkSources && state.bookmarkSources.length > 0)
      ? 'Detected local browsers (one-click merge, zero duplicates):'
      : 'No local Chrome/Edge/Brave Bookmarks file found on this user profile.';
    syncRow.appendChild(syncDesc);
    const syncBtns = document.createElement('div');
    syncBtns.style.display = 'flex';
    syncBtns.style.gap = '6px';
    syncBtns.style.flexWrap = 'wrap';
    for (const src of state.bookmarkSources || []) {
      const btn = document.createElement('button');
      btn.className = 'chip-btn';
      btn.textContent = `Import ${src.browser} (${src.bookmark_count})`;
      btn.addEventListener('click', () => post({ type: 'import_browser_bookmarks', source_id: src.id }));
      syncBtns.appendChild(btn);
    }
    const refreshSrcBtn = document.createElement('button');
    refreshSrcBtn.className = 'chip-btn';
    refreshSrcBtn.textContent = 'Rescan Browsers';
    refreshSrcBtn.addEventListener('click', () => post({ type: 'refresh_browser_sources' }));
    syncBtns.appendChild(refreshSrcBtn);
    syncRow.appendChild(syncBtns);
    gBm.appendChild(syncRow);
    root.appendChild(gBm);

    // Browser Extensions (WebView2 Unpacked MV2/MV3)
    const gExt = document.createElement('div');
    gExt.className = 'setting-group';
    const extHead = document.createElement('div');
    extHead.className = 'setting-row';
    const extLeft = document.createElement('div');
    const extTitle = document.createElement('div');
    extTitle.className = 'setting-title';
    extTitle.textContent = 'Browser Extensions (Chrome / Edge Unpacked)';
    const extDesc = document.createElement('div');
    extDesc.className = 'setting-desc';
    extDesc.textContent = 'Load unpacked extension folders containing manifest.json (MV2/MV3)';
    extLeft.appendChild(extTitle);
    extLeft.appendChild(extDesc);
    const openExtFolderBtn = document.createElement('button');
    openExtFolderBtn.className = 'chip-btn';
    openExtFolderBtn.textContent = 'Open Folder';
    openExtFolderBtn.addEventListener('click', () => post({ type: 'open_extensions_folder' }));
    extHead.appendChild(extLeft);
    extHead.appendChild(openExtFolderBtn);
    gExt.appendChild(extHead);

    const loadRow = document.createElement('div');
    loadRow.className = 'setting-row';
    const extPathIn = document.createElement('input');
    extPathIn.className = 'text-input';
    extPathIn.style.flex = '1';
    extPathIn.placeholder = 'Paste unpacked extension folder path (with manifest.json)';
    const loadExtBtn = document.createElement('button');
    loadExtBtn.className = 'chip-btn primary';
    loadExtBtn.textContent = 'Load Unpacked';
    loadExtBtn.addEventListener('click', () => {
      if (extPathIn.value.trim()) {
        post({ type: 'load_extension', folder_path: extPathIn.value.trim() });
        extPathIn.value = '';
      }
    });
    const refreshExtBtn = document.createElement('button');
    refreshExtBtn.className = 'chip-btn';
    refreshExtBtn.textContent = 'Refresh';
    refreshExtBtn.addEventListener('click', () => post({ type: 'refresh_extensions' }));
    loadRow.appendChild(extPathIn);
    loadRow.appendChild(loadExtBtn);
    loadRow.appendChild(refreshExtBtn);
    gExt.appendChild(loadRow);

    if (!state.extensions || state.extensions.length === 0) {
      const noneExt = document.createElement('div');
      noneExt.className = 'setting-desc';
      noneExt.textContent = 'No extensions loaded yet.';
      gExt.appendChild(noneExt);
    } else {
      for (const ext of state.extensions) {
        const erow = document.createElement('div');
        erow.className = 'setting-row';
        const info = document.createElement('div');
        const nm = document.createElement('div');
        nm.className = 'setting-title';
        nm.textContent = ext.name;
        const idEl = document.createElement('div');
        idEl.className = 'setting-desc';
        idEl.textContent = `ID: ${ext.id}`;
        info.appendChild(nm);
        info.appendChild(idEl);

        const actions = document.createElement('div');
        actions.style.display = 'flex';
        actions.style.alignItems = 'center';
        actions.style.gap = '8px';
        const sw = document.createElement('button');
        sw.type = 'button';
        sw.className = 'toggle-switch';
        sw.setAttribute('role', 'switch');
        sw.setAttribute('aria-checked', ext.enabled ? 'true' : 'false');
        sw.addEventListener('click', () => post({ type: 'toggle_extension', id: ext.id, enabled: !ext.enabled }));
        const rem = document.createElement('button');
        rem.className = 'chip-btn';
        rem.textContent = 'Remove';
        rem.addEventListener('click', () => post({ type: 'remove_extension', id: ext.id }));
        actions.appendChild(sw);
        actions.appendChild(rem);
        erow.appendChild(info);
        erow.appendChild(actions);
        gExt.appendChild(erow);
      }
    }
    root.appendChild(gExt);

    // Shield & Custom Filters
    const gShield = document.createElement('div');
    gShield.className = 'setting-group';
    gShield.appendChild(makeToggleRow('Proton Shield (Ad-Blocker)', 'Block trackers at the network level & collapse ad slots', state.settings.shield_enabled, (val) => {
      post({ type: 'update_settings', shield_enabled: val });
    }));
    const filterLbl = document.createElement('div');
    filterLbl.className = 'setting-desc';
    filterLbl.textContent = 'Custom Filter Rules (EasyList ||domain.com^, ##.selector, or hosts 0.0.0.0 domain):';
    const ta = document.createElement('textarea');
    ta.value = state.customFilters || '';
    const saveFilters = document.createElement('button');
    saveFilters.className = 'chip-btn';
    saveFilters.textContent = 'Save Custom Filters';
    saveFilters.addEventListener('click', () => post({ type: 'update_custom_filters', text: ta.value }));
    gShield.appendChild(filterLbl);
    gShield.appendChild(ta);
    gShield.appendChild(saveFilters);
    root.appendChild(gShield);

    // Workspaces Management
    const gWs = document.createElement('div');
    gWs.className = 'setting-group';
    const wsHead = document.createElement('div');
    wsHead.className = 'setting-row';
    const wsTitle = document.createElement('div');
    wsTitle.className = 'setting-title';
    wsTitle.textContent = 'Workspaces (Isolated Cookie Profiles)';
    wsHead.appendChild(wsTitle);
    gWs.appendChild(wsHead);

    for (const w of state.workspaces) {
      const row = document.createElement('div');
      row.className = 'setting-row';
      const info = document.createElement('span');
      info.textContent = `${w.name} (${w.color}) — Profile: ${w.profile_folder}`;
      const btns = document.createElement('div');
      btns.style.display = 'flex';
      btns.style.gap = '6px';
      const sw = document.createElement('button');
      sw.className = 'chip-btn';
      sw.textContent = w.id === state.activeWorkspaceId ? 'Active' : 'Switch';
      sw.addEventListener('click', () => post({ type: 'switch_workspace', id: w.id }));
      btns.appendChild(sw);
      if (w.id !== 'personal') {
        const del = document.createElement('button');
        del.className = 'chip-btn';
        del.textContent = 'Delete';
        del.addEventListener('click', () => post({ type: 'delete_workspace', id: w.id }));
        btns.appendChild(del);
      }
      row.appendChild(info);
      row.appendChild(btns);
      gWs.appendChild(row);
    }

    const addRow = document.createElement('div');
    addRow.className = 'setting-row';
    const nameIn = document.createElement('input');
    nameIn.className = 'text-input';
    nameIn.placeholder = 'New workspace name (e.g. Kerja)';
    const colorSel = document.createElement('select');
    for (const c of ['blue', 'green', 'orange', 'red', 'violet', 'none']) {
      const opt = document.createElement('option');
      opt.value = c;
      opt.textContent = c;
      colorSel.appendChild(opt);
    }
    const addBtn = document.createElement('button');
    addBtn.className = 'chip-btn primary';
    addBtn.textContent = 'Create Workspace';
    addBtn.addEventListener('click', () => {
      post({ type: 'create_workspace', name: nameIn.value || 'Work', color: colorSel.value, icon: 'briefcase' });
      nameIn.value = '';
    });
    addRow.appendChild(nameIn);
    addRow.appendChild(colorSel);
    addRow.appendChild(addBtn);
    gWs.appendChild(addRow);
    root.appendChild(gWs);

    const modeNote = document.createElement('div');
    modeNote.className = 'setting-desc';
    modeNote.textContent = state.portableMode
      ? 'Running in Portable Mode (all profiles and JSON stored in ./data).'
      : 'Running in Standard Mode (data stored locally in %APPDATA%\\Proton, zero telemetry).';
    root.appendChild(modeNote);
  }

  function makeSelectRow(title, desc, options, current, onChange) {
    const row = document.createElement('div');
    row.className = 'setting-row';
    const left = document.createElement('div');
    const t = document.createElement('div');
    t.className = 'setting-title';
    t.textContent = title;
    const d = document.createElement('div');
    d.className = 'setting-desc';
    d.textContent = desc;
    left.appendChild(t);
    left.appendChild(d);

    const sel = document.createElement('select');
    for (const o of options) {
      const opt = document.createElement('option');
      opt.value = o;
      opt.textContent = o;
      if (o === current) opt.selected = true;
      sel.appendChild(opt);
    }
    sel.addEventListener('change', () => onChange(sel.value));
    row.appendChild(left);
    row.appendChild(sel);
    return row;
  }

  function makeToggleRow(title, desc, current, onChange) {
    const row = document.createElement('div');
    row.className = 'setting-row';
    const left = document.createElement('div');
    const t = document.createElement('div');
    t.className = 'setting-title';
    t.textContent = title;
    const d = document.createElement('div');
    d.className = 'setting-desc';
    d.textContent = desc;
    left.appendChild(t);
    left.appendChild(d);

    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'toggle-switch';
    btn.setAttribute('role', 'switch');
    btn.setAttribute('aria-checked', current ? 'true' : 'false');
    btn.title = current ? 'On — click to turn Off' : 'Off — click to turn On';
    btn.addEventListener('click', () => onChange(!current));
    row.appendChild(left);
    row.appendChild(btn);
    return row;
  }

  function closeOverlays(syncHost = true) {
    $('palette-overlay').classList.add('hidden');
    $('sitecard-overlay').classList.add('hidden');
    $('panel-overlay').classList.add('hidden');
    state.activePanel = null;
    if (syncHost) {
      syncOverlayVisibilityToHost();
      renderStageMeta();
    }
  }

  function showToast(msg) {
    const el = $('toast');
    el.textContent = msg;
    el.classList.remove('hidden');
    clearTimeout(showToast._timer);
    showToast._timer = setTimeout(() => el.classList.add('hidden'), 2200);
  }

  // Event bindings
  $('side-fold-btn').addEventListener('click', () => post({ type: 'toggle_sidebar' }));
  $('stage-unfold-btn').addEventListener('click', () => post({ type: 'toggle_sidebar' }));
  $('top-btn-layout').addEventListener('click', () => post({ type: 'toggle_layout' }));
  $('side-new-tab').addEventListener('click', () => post({ type: 'new_tab', private: false }));
  $('top-new-tab').addEventListener('click', () => post({ type: 'new_tab', private: false }));
  $('side-workspace-btn').addEventListener('click', () => openPanel('settings'));
  $('top-workspace-btn').addEventListener('click', () => openPanel('settings'));

  $('side-address-pill').addEventListener('click', () => {
    const tab = activeTab();
    openPalette(tab && !tab.url.startsWith('proton://') ? tab.url : '');
  });

  $('newtab-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const val = $('newtab-input').value.trim();
    if (val) {
      post({ type: 'navigate', query: val, new_tab: false });
      $('newtab-input').value = '';
    }
  });

  $('inline-url-input').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      post({ type: 'navigate', query: $('inline-url-input').value, new_tab: false });
    }
  });

  $('palette-input').addEventListener('input', (e) => {
    state.paletteIdx = 0;
    post({ type: 'query_palette', query: e.target.value });
  });

  $('palette-input').addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (state.paletteItems.length) {
        state.paletteIdx = (state.paletteIdx + 1) % state.paletteItems.length;
        renderPalette();
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (state.paletteItems.length) {
        state.paletteIdx = (state.paletteIdx - 1 + state.paletteItems.length) % state.paletteItems.length;
        renderPalette();
      }
    }
  });

  $('palette-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const q = $('palette-input').value.trim();
    const item = state.paletteItems[state.paletteIdx];
    if (!q && !item) {
      const card = $('palette-card');
      card.classList.remove('shake');
      void card.offsetWidth;
      card.classList.add('shake');
      return;
    }
    if (q) {
      // Direct URL/search when user typed explicit address or query not strictly matching a command.
      const looksExplicitCommand = item && item.kind === 'action' && q.startsWith('>');
      if (looksExplicitCommand) {
        post({ type: 'execute_action', action: item.action });
      } else {
        post({ type: 'navigate', query: q, new_tab: false });
      }
    } else if (item) {
      post({ type: 'execute_action', action: item.action });
    }
    closeOverlays();
  });

  document.querySelectorAll('[data-cmd]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const cmd = btn.dataset.cmd;
      if (cmd === 'back') post({ type: 'nav_back' });
      else if (cmd === 'forward') post({ type: 'nav_forward' });
      else if (cmd === 'reload') post({ type: 'nav_reload', hard: false });
      else if (cmd === 'bookmark_page') post({ type: 'bookmark_current' });
      else if (cmd === 'toggle_reader') post({ type: 'toggle_reader' });
      else if (cmd === 'toggle_veil') post({ type: 'toggle_veil_picker' });
      else if (cmd === 'always_on_top') post({ type: 'toggle_always_on_top' });
      else if (cmd === 'swap_split') post({ type: 'swap_split' });
      else if (cmd === 'separate_split') post({ type: 'separate_split' });
      else if (cmd === 'toggle_split_orient') post({ type: 'toggle_split', orientation: 'vertical' });
    });
  });

  document.querySelectorAll('[data-open-panel]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const p = btn.dataset.openPanel;
      if (p === 'palette') openPalette('');
      else if (p === 'site_card') openSiteCard();
      else openPanel(p);
    });
  });

  document.querySelectorAll('.panel-tab').forEach((btn) => {
    btn.addEventListener('click', () => openPanel(btn.dataset.panel));
  });

  document.querySelectorAll('[data-close-overlay]').forEach((btn) => {
    btn.addEventListener('click', () => closeOverlays());
  });

  document.querySelectorAll('.overlay').forEach((ov) => {
    ov.addEventListener('click', (e) => {
      if (e.target === ov) closeOverlays();
    });
  });

  document.querySelectorAll('[data-win]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const w = btn.dataset.win;
      const action = w === 'minimize' ? 'minimize' : w === 'maximize' ? 'maximize_restore' : 'close';
      post({ type: 'window_action', action });
    });
  });

  // Site card controls
  $('sc-toggle-shield').addEventListener('click', () => {
    if (state.siteInfo && state.siteInfo.host) {
      post({ type: 'toggle_shield_site', host: state.siteInfo.host });
    }
  });
  $('sc-toggle-awake').addEventListener('click', () => {
    const tab = activeTab();
    if (tab) post({ type: 'toggle_keep_awake', id: tab.id });
  });
  $('sc-reader').addEventListener('click', () => {
    closeOverlays();
    post({ type: 'toggle_reader' });
  });
  $('sc-hide-el').addEventListener('click', () => {
    closeOverlays();
    post({ type: 'toggle_veil_picker' });
  });
  $('sc-clean-copy').addEventListener('click', () => {
    post({ type: 'copy_clean_link', url: null });
    closeOverlays();
  });
  $('sc-bookmark').addEventListener('click', () => {
    const tab = activeTab();
    if (tab) post({ type: 'add_bookmark', title: tab.title, url: tab.url });
  });
  $('sc-restore-all').addEventListener('click', () => {
    if (state.siteInfo && state.siteInfo.host) {
      post({ type: 'restore_all_veils', host: state.siteInfo.host });
    }
  });

  // Peek bar controls
  $('peek-promote').addEventListener('click', () => post({ type: 'promote_peek_to_tab' }));
  $('peek-close').addEventListener('click', () => post({ type: 'close_peek' }));

  // Sidebar virtualized scroll
  $('side-tabs-scroll').addEventListener('scroll', renderSidebarTabs);

  // Sidebar resize drag
  (() => {
    const handle = $('sidebar-resize');
    let resizing = false;
    handle.addEventListener('mousedown', (e) => {
      e.preventDefault();
      resizing = true;
      handle.classList.add('active');
    });
    window.addEventListener('mousemove', (e) => {
      if (!resizing) return;
      const width = e.clientX < 96 ? 56 : Math.max(120, Math.min(440, e.clientX));
      state.settings.sidebar_width = width;
      applyTheme();
      post({ type: 'resize_sidebar', width });
    });
    window.addEventListener('mouseup', () => {
      if (resizing) {
        resizing = false;
        handle.classList.remove('active');
      }
    });
  })();

  // Split divider drag
  (() => {
    const div = $('split-divider');
    let dragging = false;
    div.addEventListener('mousedown', (e) => {
      e.preventDefault();
      dragging = true;
      div.classList.add('active');
    });
    window.addEventListener('mousemove', (e) => {
      if (!dragging) return;
      const rect = $('page-card').getBoundingClientRect();
      const ws = currentWorkspace();
      const split = ws && ws.split;
      if (!split || rect.width <= 0 || rect.height <= 0) return;
      const ratio = split.orientation === 'horizontal'
        ? (e.clientX - rect.left) / rect.width
        : (e.clientY - rect.top) / rect.height;
      post({ type: 'resize_split', ratio: Math.max(0.2, Math.min(0.8, ratio)) });
    });
    window.addEventListener('mouseup', () => {
      if (dragging) {
        dragging = false;
        div.classList.remove('active');
      }
    });
  })();

  // Frameless window drag & double-click maximize
  document.addEventListener('mousedown', (e) => {
    const drag = e.target.closest('.drag-region');
    if (drag && !e.target.closest('.no-drag')) {
      if (e.detail === 2) {
        post({ type: 'window_action', action: 'maximize_restore' });
      } else if (e.button === 0) {
        post({ type: 'start_window_drag' });
      }
    }
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (state.peek.open) {
        post({ type: 'close_peek' });
      } else if (hasOpenOverlay()) {
        closeOverlays();
      }
    }
  });

  // Host event listener
  if (window.chrome && window.chrome.webview) {
    window.chrome.webview.addEventListener('message', (event) => {
      const msg = event.data;
      if (!msg || !msg.type) return;

      switch (msg.type) {
        case 'init_state':
          state.theme = msg.theme;
          state.settings = msg.settings;
          state.workspaces = msg.workspaces;
          state.activeWorkspaceId = msg.active_workspace_id;
          state.tabs = msg.tabs;
          state.activeTabId = msg.active_tab_id;
          state.bookmarks = msg.bookmarks;
          state.bookmarkSources = msg.bookmark_sources || [];
          state.downloads = msg.downloads;
          state.customFilters = msg.custom_filters;
          state.portableMode = msg.portable_mode;
          state.alwaysOnTop = msg.always_on_top;
          state.isMaximized = msg.is_maximized;
          applyTheme();
          renderAllTabsAndStage();
          break;
        case 'theme_changed':
          state.theme = msg.theme;
          applyTheme();
          break;
        case 'settings_updated':
          state.settings = msg.settings;
          applyTheme();
          renderAllTabsAndStage();
          if (state.activePanel === 'settings') renderPanelContent();
          break;
        case 'workspaces_updated':
          state.workspaces = msg.workspaces;
          state.activeWorkspaceId = msg.active_workspace_id;
          state.tabs = msg.tabs;
          state.activeTabId = msg.active_tab_id;
          applyTheme();
          renderAllTabsAndStage();
          if (state.activePanel === 'settings') renderPanelContent();
          break;
        case 'tab_created':
          state.tabs.push(msg.tab);
          renderAllTabsAndStage();
          break;
        case 'tab_updated': {
          const idx = state.tabs.findIndex((t) => t.id === msg.tab.id);
          if (idx >= 0) state.tabs[idx] = msg.tab;
          else state.tabs.push(msg.tab);
          renderAllTabsAndStage();
          break;
        }
        case 'tab_activated':
          state.activeTabId = msg.id;
          renderAllTabsAndStage();
          if (msg.id) {
            const tab = activeTab();
            if (tab && (tab.url === 'proton://newtab' || tab.url === 'about:blank')) {
              setTimeout(() => $('newtab-input').focus(), 20);
            }
          }
          break;
        case 'tab_closed':
          state.tabs = state.tabs.filter((t) => t.id !== msg.id);
          state.activeTabId = msg.next_active_id;
          renderAllTabsAndStage();
          break;
        case 'bookmarks_updated':
          state.bookmarks = msg.bookmarks;
          if (state.activePanel === 'bookmarks') renderPanelContent();
          renderStageMeta();
          break;
        case 'browser_sources_updated':
          state.bookmarkSources = msg.sources || [];
          if (state.activePanel === 'bookmarks' || state.activePanel === 'settings') renderPanelContent();
          break;
        case 'extensions_updated':
          state.extensions = msg.extensions || [];
          if (state.activePanel === 'settings') renderPanelContent();
          break;
        case 'history_results':
          state.history = msg.entries;
          if (state.activePanel === 'history') renderPanelContent();
          break;
        case 'downloads_updated':
          state.downloads = msg.downloads;
          if (state.activePanel === 'downloads') renderPanelContent();
          break;
        case 'palette_results':
          state.paletteItems = msg.items;
          state.paletteIdx = 0;
          renderPalette();
          break;
        case 'site_info':
          state.siteInfo = msg;
          if (!$('sitecard-overlay').classList.contains('hidden')) openSiteCard();
          break;
        case 'peek_changed':
          state.peek = { open: msg.open, url: msg.url, title: msg.title };
          $('peek-overlay').classList.toggle('hidden', !msg.open);
          $('peek-url').textContent = msg.url;
          $('peek-title').textContent = msg.title || 'Preview';
          renderStageMeta();
          break;
        case 'window_state_changed':
          state.isMaximized = msg.is_maximized;
          state.alwaysOnTop = msg.always_on_top;
          applyTheme();
          break;
        case 'ui_overlay_command':
          if (msg.command === 'open_address') {
            const tab = activeTab();
            openPalette(tab && !tab.url.startsWith('proton://') ? tab.url : '');
          } else if (msg.command === 'open_new_tab_prompt') {
            openPalette('');
          } else if (msg.command === 'open_palette') {
            openPalette('');
          } else if (msg.command === 'open_bookmarks') {
            openPanel('bookmarks');
          } else if (msg.command === 'open_history') {
            openPanel('history');
          } else if (msg.command === 'open_downloads') {
            openPanel('downloads');
          } else if (msg.command === 'open_extensions') {
            openPanel('extensions');
          } else if (msg.command === 'open_settings') {
            openPanel('settings');
          } else if (msg.command === 'open_site_card') {
            openSiteCard();
          } else if (msg.command === 'close_overlays') {
            closeOverlays();
          } else if (msg.command === 'address_shake') {
            const card = $('palette-card');
            card.classList.remove('shake');
            void card.offsetWidth;
            card.classList.add('shake');
          }
          break;
        case 'toast':
          showToast(msg.message);
          break;
      }
    });
  }

  post({ type: 'ui_ready' });
})();
