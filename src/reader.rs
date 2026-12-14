/// Reading Mode stylesheet and article extractor ported from Search Reader.swift and Design.md.
const READER_CSS: &str = concat!(
    ":root{color-scheme:light;--r-ground:#fff;--r-ink:#171717;--r-quiet:#a3a3a3;",
    "--r-aside:#555;--r-rule:#e8e8e8;--r-code:#f5f5f5;--r-picture:none}",
    ":root[data-proton-look=dark]{color-scheme:dark;--r-ground:#1c1c1c;--r-ink:#e0e0e0;",
    "--r-quiet:#8a8a8a;--r-aside:#a8a8a8;--r-rule:#333;--r-code:#2a2a2a;--r-picture:brightness(.92)}",
    "html,body{background:var(--r-ground) !important;margin:0 !important;padding:0 !important}",
    "#proton-reader{max-width:38em;margin:0 auto;padding:72px 24px 160px;",
    "font:400 18px/1.72 Georgia,\"Times New Roman\",ui-serif,serif;color:var(--r-ink)}",
    "#proton-reader h1{font:600 30px/1.24 \"Google Sans\",\"Segoe UI Variable Display\",\"Segoe UI\",system-ui,sans-serif;",
    "margin:0 0 8px;letter-spacing:-0.01em}",
    "#proton-reader .proton-from{font:400 12px/1 \"Google Sans\",\"Segoe UI Variable Text\",\"Segoe UI\",sans-serif;",
    "color:var(--r-quiet);margin:0 0 40px;text-transform:uppercase;letter-spacing:.06em}",
    "#proton-reader p{margin:0 0 1.35em}",
    "#proton-reader img,#proton-reader video,#proton-reader iframe{max-width:100%;height:auto;border-radius:6px;margin:1.6em 0;display:block}",
    "#proton-reader img{filter:var(--r-picture)}",
    "#proton-reader iframe{width:100%;aspect-ratio:16/9;border:0}",
    "#proton-reader a{color:var(--r-ink);text-underline-offset:3px}",
    "#proton-reader h2,#proton-reader h3{font:600 20px/1.3 \"Google Sans\",\"Segoe UI Variable Display\",\"Segoe UI\",sans-serif;margin:2em 0 .6em}",
    "#proton-reader pre,#proton-reader code{font-family:\"Cascadia Code\",Consolas,ui-monospace,monospace;font-size:14px}",
    "#proton-reader pre{background:var(--r-code);padding:14px;border-radius:8px;overflow:auto}",
    "#proton-reader blockquote{margin:1.6em 0;padding-left:1.2em;border-left:2px solid var(--r-rule);color:var(--r-aside)}",
    "#proton-reader ul,#proton-reader ol{margin:0 0 1.35em;padding-left:1.4em}",
    "#proton-reader hr{border:0;border-top:1px solid var(--r-rule);margin:2.4em 0}",
    "#proton-reader table{border-collapse:collapse;font:400 15px/1.5 \"Google Sans\",\"Segoe UI Variable Text\",\"Segoe UI\",sans-serif}",
    "#proton-reader th,#proton-reader td{border-bottom:1px solid var(--r-rule);padding:8px 12px 8px 0;text-align:left}"
);

/// Builds JS payload to toggle Reading Mode cleanly on the current page.
pub fn reader_toggle_script(is_dark: bool) -> String {
    let look = if is_dark { "dark" } else { "light" };
    let css = serde_json::to_string(READER_CSS).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        r#"(function() {{
  if (document.getElementById('proton-reader')) {{
    location.reload();
    return;
  }}
  function prose(el) {{
    var ps = el.querySelectorAll('p');
    if (ps.length < 2) return 0;
    var letters = 0;
    for (var i = 0; i < ps.length; i++) letters += (ps[i].innerText || '').length;
    if (letters < 400) return 0;
    var whole = (el.textContent || '').length;
    if (!whole) return 0;
    var inside = 0, links = el.querySelectorAll('a');
    for (var j = 0; j < links.length; j++) inside += (links[j].textContent || '').length;
    return letters * (1 - Math.min(inside / whole, 1));
  }}
  function best() {{
    var candidates = document.querySelectorAll('article, main, [role="main"], .post, .entry, .article, .content, #content, div, section');
    var top = null, mark = 0;
    for (var i = 0; i < candidates.length; i++) {{
      var el = candidates[i], score = prose(el);
      if (!score) continue;
      if (!top) {{ top = el; mark = score; continue; }}
      if (top.contains(el)) {{ if (score * 1.25 > mark) {{ top = el; mark = score; }} }}
      else if (el.contains(top)) {{ if (score > mark * 1.25) {{ top = el; mark = score; }} }}
      else if (score > mark) {{ top = el; mark = score; }}
    }}
    return top;
  }}
  var article = best();
  if (!article) return;

  var late = ['data-src', 'data-original', 'data-lazy-src', 'data-lazy', 'data-full-src'];
  var imgs = article.querySelectorAll('img');
  for (var i = 0; i < imgs.length; i++) {{
    var im = imgs[i];
    var real = im.currentSrc || im.getAttribute('src') || '';
    if (!real || real.indexOf('data:image') === 0 || im.naturalWidth <= 2) {{
      for (var k = 0; k < late.length; k++) {{
        var v = im.getAttribute(late[k]);
        if (v) {{ real = v; break; }}
      }}
    }}
    if (real) im.setAttribute('src', real);
  }}

  var heading = document.querySelector('h1');
  var title = (heading && heading.innerText.trim()) || document.title;
  var wrap = document.createElement('div');
  wrap.id = 'proton-reader';
  wrap.innerHTML = article.innerHTML;

  var clutter = wrap.querySelectorAll('script,style,noscript,form,nav,aside,footer,button,input,select,textarea,[role="complementary"],[role="navigation"],[role="banner"],[aria-hidden="true"],[class*="newsletter" i]');
  for (var c = 0; c < clutter.length; c++) {{
    if (clutter[c].className && /newsletter/i.test(clutter[c].className) && clutter[c].querySelectorAll('p').length >= 3) continue;
    clutter[c].remove();
  }}
  var styled = wrap.querySelectorAll('[style]');
  for (var s = 0; s < styled.length; s++) styled[s].removeAttribute('style');
  var ownH1 = wrap.querySelector('h1');
  if (ownH1 && ownH1.textContent.replace(/\s+/g, ' ').trim().toLowerCase() === title.replace(/\s+/g, ' ').toLowerCase()) ownH1.remove();

  var theirs = document.querySelectorAll('style, link[rel~="stylesheet" i]');
  for (var t = 0; t < theirs.length; t++) {{
    if ((theirs[t].id || '').indexOf('proton-') !== 0) theirs[t].remove();
  }}
  document.documentElement.setAttribute('data-proton-look', '{look}');
  document.documentElement.removeAttribute('style');
  document.body.removeAttribute('style');
  var st = document.createElement('style');
  st.id = 'proton-reader-sheet';
  st.textContent = {css};
  var h1 = document.createElement('h1');
  h1.textContent = title;
  var from = document.createElement('p');
  from.className = 'proton-from';
  from.textContent = location.host.replace(/^www\./, '');
  wrap.insertBefore(from, wrap.firstChild);
  wrap.insertBefore(h1, wrap.firstChild);
  document.body.innerHTML = '';
  (document.head || document.documentElement).appendChild(st);
  document.body.appendChild(wrap);
  window.scrollTo(0, 0);
}})();"#
    )
}
