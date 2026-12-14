use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::shield::normalize_host;
use crate::storage::now_unix_secs;

/// Persisted hidden element rule for a single host (ported from Search Curtain.swift).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VeilRule {
    pub selector: String,
    pub label: String,
    #[serde(default)]
    pub note: String,
    pub created_at_secs: u64,
}

/// Manages per-site hidden CSS selectors (`hidden.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CurtainStore {
    pub by_host: HashMap<String, Vec<VeilRule>>,
}

impl CurtainStore {
    pub fn rules_for_host(&self, host: Option<&str>) -> &[VeilRule] {
        let Some(clean) = host.and_then(normalize_host) else {
            return &[];
        };
        self.by_host.get(&clean).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn hide(&mut self, host: &str, selector: &str, label: &str, note: &str) -> bool {
        let Some(clean_host) = normalize_host(host) else {
            return false;
        };
        let sel = selector.trim();
        if sel.is_empty() || sel.len() > 512 {
            return false;
        }
        let list = self.by_host.entry(clean_host).or_default();
        if list.iter().any(|r| r.selector == sel) {
            return false;
        }
        list.push(VeilRule {
            selector: sel.to_owned(),
            label: if label.trim().is_empty() {
                sel.to_owned()
            } else {
                label.trim().to_owned()
            },
            note: note.trim().to_owned(),
            created_at_secs: now_unix_secs(),
        });
        true
    }

    pub fn restore(&mut self, host: &str, selector: &str) -> bool {
        let Some(clean_host) = normalize_host(host) else {
            return false;
        };
        let Some(list) = self.by_host.get_mut(&clean_host) else {
            return false;
        };
        let before = list.len();
        list.retain(|r| r.selector != selector);
        if list.is_empty() {
            self.by_host.remove(&clean_host);
        }
        before != self.by_host.get(&clean_host).map_or(0, Vec::len)
    }

    #[cfg(test)]
    pub fn undo_last(&mut self, host: &str) -> Option<VeilRule> {
        let clean_host = normalize_host(host)?;
        let list = self.by_host.get_mut(&clean_host)?;
        let popped = list.pop();
        if list.is_empty() {
            self.by_host.remove(&clean_host);
        }
        popped
    }

    pub fn restore_all(&mut self, host: &str) -> bool {
        let Some(clean_host) = normalize_host(host) else {
            return false;
        };
        self.by_host.remove(&clean_host).is_some()
    }

    /// Generates high-specificity hiding CSS; each selector stands in its own `:is(...)` rule.
    pub fn css_for_host(&self, host: Option<&str>) -> String {
        let rules = self.rules_for_host(host);
        if rules.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        for rule in rules {
            out.push_str(&format!(
                ":is({}):not(#proton-veiled):not(#proton-veiled):not(#proton-veiled) {{ display: none !important; }}\n",
                rule.selector
            ));
        }
        out
    }
}

/// Returns JS snippet that activates or deactivates interactive Element Hider overlay on a page.
pub fn picker_toggle_script(tab_id: u64, activate: bool) -> String {
    if !activate {
        return String::from("if (window.__protonStopVeilPicker) window.__protonStopVeilPicker();");
    }
    format!(
        r#"(function() {{
  if (window.__protonVeilPickerActive) {{
    if (window.__protonStopVeilPicker) window.__protonStopVeilPicker();
    return;
  }}
  window.__protonVeilPickerActive = true;

  var box = document.createElement('div');
  box.id = 'proton-veil-box';
  box.style.cssText = 'position:fixed;z-index:2147483646;pointer-events:none;border:2px solid #171717;background:rgba(23,23,23,0.08);border-radius:4px;display:none;transition:all 70ms ease-out;';
  var tag = document.createElement('div');
  tag.style.cssText = 'position:absolute;top:-22px;left:0;font:500 11px "Segoe UI Variable Text","Segoe UI",sans-serif;color:#fff;background:#171717;padding:2px 7px;border-radius:4px;white-space:nowrap;';
  box.appendChild(tag);
  document.documentElement.appendChild(box);

  var current = null;
  var trail = [];
  var known = {{ nav:'Navigation', header:'Header', footer:'Footer', aside:'Sidebar', form:'Form', dialog:'Dialog', video:'Video', img:'Image', button:'Button', iframe:'Embed', figure:'Figure', table:'Table' }};

  function labelFor(el) {{
    var aria = el.getAttribute && (el.getAttribute('aria-label') || el.getAttribute('title'));
    if (aria && aria.trim()) return aria.trim().slice(0, 40);
    var t = el.tagName.toLowerCase();
    if (known[t]) return known[t];
    var txt = (el.innerText || '').trim().replace(/\s+/g, ' ');
    return txt ? txt.slice(0, 40) : t;
  }}

  function steadyId(id) {{
    return /^[a-zA-Z][\w-]{{0,59}}$/.test(id) && !/\d{{3,}}/.test(id);
  }}

  function steadyClass(c) {{
    return /^[a-zA-Z][\w-]{{2,29}}$/.test(c) && !/\d{{3,}}/.test(c) && !/^(css|sc|jsx|emotion|svelte|styles?)-/.test(c);
  }}

  function only(sel, el) {{
    try {{
      var found = document.querySelectorAll(sel);
      return found.length === 1 && found[0] === el;
    }} catch (e) {{ return false; }}
  }}

  function selectorFor(el) {{
    if (el.id && steadyId(el.id) && only('#' + CSS.escape(el.id), el)) return '#' + CSS.escape(el.id);
    var t = el.tagName.toLowerCase();
    var hooks = ['data-testid', 'data-test', 'data-qa', 'data-cy'];
    for (var i = 0; i < hooks.length; i++) {{
      var v = el.getAttribute && el.getAttribute(hooks[i]);
      if (v) {{
        var s = t + '[' + hooks[i] + '="' + CSS.escape(v) + '"]';
        if (only(s, el)) return s;
      }}
    }}
    var parts = [], node = el;
    while (node && node.nodeType === 1 && node !== document.documentElement) {{
      if (node === document.body) {{ parts.unshift('body'); break; }}
      if (node !== el && node.id && steadyId(node.id) && only('#' + CSS.escape(node.id), node)) {{
        parts.unshift('#' + CSS.escape(node.id));
        break;
      }}
      var p = node.parentElement;
      var step = node.tagName.toLowerCase();
      if (p) {{
        var kin = Array.prototype.filter.call(p.children, function(c) {{ return c.tagName === node.tagName; }});
        step += ':nth-of-type(' + (kin.indexOf(node) + 1) + ')';
      }}
      if (node === el && typeof el.className === 'string') {{
        var cls = el.className.trim().split(/\s+/).filter(steadyClass).slice(0, 2);
        if (cls.length) step = step.replace(':nth-of-type', '.' + cls.map(CSS.escape).join('.') + ':nth-of-type');
      }}
      parts.unshift(step);
      node = p;
    }}
    return parts.join(' > ');
  }}

  function highlight(el) {{
    current = el;
    if (!el || el === document.documentElement || el === document.body) {{
      box.style.display = 'none';
      return;
    }}
    var r = el.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = r.left + 'px';
    box.style.top = r.top + 'px';
    box.style.width = r.width + 'px';
    box.style.height = r.height + 'px';
    tag.textContent = labelFor(el) + ' (Click hide · ↑/↓ expand · Esc done)';
    tag.style.top = r.top >= 26 ? '-22px' : '4px';
  }}

  function onMove(e) {{
    var el = document.elementFromPoint(e.clientX, e.clientY);
    if (el && el !== box && !box.contains(el)) {{
      trail = [];
      highlight(el);
    }}
  }}

  function onClick(e) {{
    if (!current) return;
    e.preventDefault();
    e.stopPropagation();
    var sel = selectorFor(current);
    var lbl = labelFor(current);
    var r = current.getBoundingClientRect();
    var note = Math.round(r.width) + 'x' + Math.round(r.height);
    current.style.setProperty('display', 'none', 'important');
    if (window.chrome && window.chrome.webview) {{
      window.chrome.webview.postMessage({{
        proton_page_event: 'veil_pick',
        tab_id: {tab_id},
        selector: sel,
        label: lbl,
        note: note
      }});
    }}
    highlight(null);
  }}

  function onKey(e) {{
    if (e.key === 'Escape') {{
      e.preventDefault();
      stop();
    }} else if (e.key === 'ArrowUp' && current && current.parentElement && current.parentElement !== document.documentElement) {{
      e.preventDefault();
      trail.push(current);
      highlight(current.parentElement);
    }} else if (e.key === 'ArrowDown' && trail.length) {{
      e.preventDefault();
      highlight(trail.pop());
    }}
  }}

  function stop() {{
    window.__protonVeilPickerActive = false;
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    if (box && box.parentNode) box.parentNode.removeChild(box);
    if (window.chrome && window.chrome.webview) {{
      window.chrome.webview.postMessage({{
        proton_page_event: 'veil_stop',
        tab_id: {tab_id}
      }});
    }}
  }}

  window.__protonStopVeilPicker = stop;
  document.addEventListener('mousemove', onMove, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_restores_and_generates_isolated_css_rules() {
        let mut store = CurtainStore::default();
        assert!(store.hide(
            "www.example.com",
            "#cookie-banner",
            "Cookie Banner",
            "800x60"
        ));
        assert!(!store.hide("example.com", "#cookie-banner", "Dup", ""));
        assert!(store.hide("example.com", ".newsletter-modal", "Newsletter", "400x300"));

        let css = store.css_for_host(Some("example.com"));
        assert!(css.contains(":is(#cookie-banner):not(#proton-veiled)"));
        assert!(css.contains(":is(.newsletter-modal):not(#proton-veiled)"));

        let undone = store.undo_last("example.com").expect("undo last");
        assert_eq!(undone.selector, ".newsletter-modal");
        assert_eq!(store.rules_for_host(Some("example.com")).len(), 1);
    }
}
