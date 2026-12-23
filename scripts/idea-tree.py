#!/usr/bin/env python3
"""Ideeënboom: één JSON-bestand → interactieve HTML-pagina + Markdown (met Mermaid-mindmap).

Eén script voor alle bomen: dit bestand in SkirmTAK is de enige versie (meshtolk en het airsoft-overzicht roepen het
aan). Alleen de standaardbibliotheek.

    python3 scripts/ideeenboom.py docs/ideeenboom.json --html site/boom/index.html --md docs/IDEEENBOOM.md

JSON-vorm:
{
  "titel": "...", "intro": "...", "taal": "nl" | "en", "repo": "https://github.com/... (optioneel, voor branch-links)",
  "terug": {"href": "/", "tekst": "..."} (optioneel), "css": "/style.css" (optioneel, extra stylesheet),
  "takken": [ knoop, ... ]
}
Samenvoegen: een bron met "bronnen": [{"pad": "../skirmtak/docs/idea-tree.json", "prefix": "st", "titel": "…",
"status": "…", "tekst": "…", "doc": "…"}, …] hangt elke boom als eigen tak in. Ids krijgen "<prefix>-" ervoor;
"extra_vereist": {"mt-st-gateway": ["st-meshcore"]} legt verbanden tussen projecten.
knoop = {
  "id": "uniek-kort", "titel": "...", "status": "klaar|test|bezig|volgende|idee|onderzoek|geparkeerd",
  "soort": "keuze" (optioneel: een splitsing; de kinderen zijn de opties),
  "tekst": "één of twee zinnen", "branch": "git-branch" (optioneel), "doc": "pad of URL" (optioneel),
  "vereist": ["id", ...] (optioneel), "kinderen": [ knoop, ... ] (optioneel)
}
"""

import argparse
import html
import json
import os
import re
import sys

STATUS = ["klaar", "test", "bezig", "volgende", "idee", "onderzoek", "geparkeerd"]
KLEUR = {
    "klaar": ("#1f3320", "#9fd68a"), "test": ("#1b2c3d", "#8cc4ef"), "bezig": ("#3a2c12", "#f2c46b"),
    "volgende": ("#3a1f12", "#f29a6b"), "idee": ("#2c2433", "#c9a6e8"), "onderzoek": ("#123330", "#7fd6c8"),
    "geparkeerd": ("#262a2b", "#9aa3a5"),
}
EMOJI = {"klaar": "✅", "test": "🧪", "bezig": "🚧", "volgende": "⏭️", "idee": "💡", "onderzoek": "🔍", "geparkeerd": "💤"}
LABELS = {
    "nl": {
        "status": {"klaar": "klaar", "test": "experimenteel", "bezig": "bezig", "volgende": "volgende", "idee": "idee",
                   "onderzoek": "onderzoek", "geparkeerd": "geparkeerd"},
        "zoek": "Zoek in de boom…", "alles_open": "Alles open", "alles_dicht": "Alles dicht", "vereist": "vereist",
        "maakt_mogelijk": "maakt mogelijk", "keuze": "keuze: één of meer van deze wegen", "branch": "branch",
        "doc": "doc", "knopen": "ideeën", "alle": "alle", "gegenereerd": "Gegenereerd uit", "met": "met",
        "md_kaart": "Kaart (twee niveaus)", "md_boom": "De hele boom", "md_legenda": "Legenda",
        "md_bijdragen": "Een tak toevoegen",
        "md_bijdragen_tekst": (
            "1. Voeg een knoop toe in `{bron}` (id, titel, status, tekst; eventueel `vereist`, `branch`, `doc`).\n"
            "2. Verken je een nieuwe kant? Maak een branch `idee/<id>` en zet die bij `branch`.\n"
            "3. Draai `python3 {script} {bron} --html … --md …` en commit de bron en de uitvoer samen.\n"
            "4. Een keuzepunt (`\"soort\": \"keuze\"`) houdt alle opties zichtbaar, ook de afgevallen opties "
            "(status `geparkeerd`, met de reden in de tekst)."),
    },
    "en": {
        "status": {"klaar": "done", "test": "experimental", "bezig": "in progress", "volgende": "next", "idee": "idea",
                   "onderzoek": "research", "geparkeerd": "parked"},
        "zoek": "Search the tree…", "alles_open": "Expand all", "alles_dicht": "Collapse all", "vereist": "requires",
        "maakt_mogelijk": "enables", "keuze": "choice: one or more of these paths", "branch": "branch",
        "doc": "doc", "knopen": "ideas", "alle": "all", "gegenereerd": "Generated from", "met": "with",
        "md_kaart": "Map (two levels)", "md_boom": "The whole tree", "md_legenda": "Legend",
        "md_bijdragen": "Adding a branch",
        "md_bijdragen_tekst": (
            "1. Add a node to `{bron}` (id, title, status, text; optionally `vereist` = requires, `branch`, `doc`).\n"
            "2. Exploring a new direction? Create a git branch `idee/<id>` and put it in `branch`.\n"
            "3. Run `python3 {script} {bron} --html … --md …` and commit the source and the output together.\n"
            "4. A choice point (`\"soort\": \"keuze\"`) keeps every option visible, including the ones we dropped "
            "(status `geparkeerd` = parked, with the reason in the text)."),
    },
}


def laad(pad):
    data = json.load(open(pad, encoding="utf-8"))
    if "bronnen" not in data:
        return data
    takken = []
    for b in data["bronnen"]:
        sub = laad(os.path.join(os.path.dirname(pad), b["pad"]))
        pre, repo = b["prefix"], sub.get("repo")

        def herschrijf(k, pre=pre, repo=repo):
            k = dict(k)
            k["id"] = f"{pre}-{k['id']}"
            k["vereist"] = [f"{pre}-{v}" for v in k.get("vereist", [])]
            k.setdefault("_repo", repo)
            k["kinderen"] = [herschrijf(c) for c in k.get("kinderen", [])]
            return k

        takken.append({"id": pre, "titel": b.get("titel", sub["titel"]), "status": b.get("status", "test"),
                       "tekst": b.get("tekst", sub.get("intro", "")), "_repo": repo,
                       **({"doc": b["doc"]} if b.get("doc") else {}),
                       "kinderen": [herschrijf(k) for k in sub["takken"]]})
    data["takken"] = takken + data.get("takken", [])
    extra = data.get("extra_vereist", {})
    for k, _, _ in alle_knopen(data["takken"]):
        k["vereist"] = k.get("vereist", []) + [v for v in extra.get(k["id"], []) if v not in k.get("vereist", [])]
    return data


def alle_knopen(takken, ouder=None, diepte=0):
    for k in takken:
        yield k, ouder, diepte
        yield from alle_knopen(k.get("kinderen", []), k, diepte + 1)


def controleer(data):
    ids, fouten = {}, []
    for k, _, _ in alle_knopen(data["takken"]):
        for veld in ("id", "titel", "status"):
            if veld not in k:
                fouten.append(f"knoop zonder {veld}: {k.get('titel') or k.get('id')}")
        if k.get("status") not in STATUS:
            fouten.append(f"{k.get('id')}: onbekende status {k.get('status')!r}")
        if k.get("id") in ids:
            fouten.append(f"dubbel id: {k['id']}")
        ids[k.get("id")] = k
    for k, _, _ in alle_knopen(data["takken"]):
        for v in k.get("vereist", []):
            if v not in ids:
                fouten.append(f"{k['id']}: vereist onbekend id {v!r}")
    if fouten:
        sys.exit("ideeënboom ongeldig:\n  " + "\n  ".join(fouten))
    return ids


def link(href, repo=None):
    if href.startswith(("http://", "https://", "/", "#")):
        return href
    return f"{repo}/blob/main/{href}" if repo else href


def html_pagina(data, ids, bron, script):
    L = LABELS[data.get("taal", "nl")]
    e = html.escape
    repo = data.get("repo")
    maakt = {i: [] for i in ids}
    for k, _, _ in alle_knopen(data["takken"]):
        for v in k.get("vereist", []):
            maakt[v].append(k["id"])
    telling = {s: 0 for s in STATUS}
    for k, _, _ in alle_knopen(data["takken"]):
        telling[k["status"]] += 1

    def knoop(k, diepte):
        s = k["status"]
        kids = k.get("kinderen", [])
        badge = f'<span class="st st-{s}">{e(L["status"][s])}</span>'
        keuze = f'<span class="keuze" title="{e(L["keuze"])}">⑂</span>' if k.get("soort") == "keuze" else ""
        meta = []
        krepo = k.get("_repo", repo)
        if k.get("branch"):
            b = k["branch"]
            href = f"{krepo}/tree/{b}" if krepo else None
            meta.append(f'<a class="chip br" href="{e(href)}">⎇ {e(b)}</a>' if href else f'<span class="chip br">⎇ {e(b)}</span>')
        if k.get("doc"):
            meta.append(f'<a class="chip" href="{e(link(k["doc"], krepo))}">📄 {e(L["doc"])}</a>')
        for v in k.get("vereist", []):
            meta.append(f'<a class="chip ver" href="#{e(v)}" data-naar="{e(v)}">← {e(L["vereist"])}: {e(ids[v]["titel"])}</a>')
        for m in maakt[k["id"]]:
            meta.append(f'<a class="chip mm" href="#{e(m)}" data-naar="{e(m)}">→ {e(L["maakt_mogelijk"])}: {e(ids[m]["titel"])}</a>')
        tekst = f'<p>{e(k["tekst"])}</p>' if k.get("tekst") else ""
        metahtml = f'<div class="meta">{"".join(meta)}</div>' if meta else ""
        kop = f'<span class="titel">{keuze}{e(k["titel"])}</span>{badge}'
        cls = f'knoop s-{s}' + (" is-keuze" if k.get("soort") == "keuze" else "")
        if kids:
            binnen = "".join(knoop(c, diepte + 1) for c in kids)
            open_ = " open" if diepte < data.get("open_diepte", 1) else ""
            return (f'<li class="{cls}" id="{e(k["id"])}" data-status="{s}"><details{open_}><summary>{kop}</summary>'
                    f'{tekst}{metahtml}<ul>{binnen}</ul></details></li>')
        return f'<li class="{cls} blad" id="{e(k["id"])}" data-status="{s}"><div class="kop">{kop}</div>{tekst}{metahtml}</li>'

    filters = "".join(
        f'<button class="f st st-{s}" data-f="{s}" aria-pressed="true">{EMOJI[s]} {e(L["status"][s])} · {telling[s]}</button>'
        for s in STATUS if telling[s])
    stcss = "".join(f".st-{s}{{background:{a};color:{b}}} .s-{s}>details>summary::before,.s-{s}.blad>.kop::before{{background:{b}}}" for s, (a, b) in KLEUR.items())
    def tel(k):
        t = {}
        for n, _, _ in alle_knopen([k]):
            t[n["status"]] = t.get(n["status"], 0) + 1
        return t

    kaarten = []
    for k in data["takken"]:
        t = tel(k)
        stippen = "".join(f'<span class="st st-{s_}" title="{e(L["status"][s_])}">{t[s_]}</span>' for s_ in STATUS if s_ in t)
        kaarten.append(f'<a class="tak" href="#{e(k["id"])}" data-naar="{e(k["id"])}"><b>{e(k["titel"])}</b><span>{stippen}</span></a>')
    overzicht = f'<nav class="overzicht">{"".join(kaarten)}</nav>'
    terug = data.get("terug")
    terughtml = f'<a class="terug" href="{e(terug["href"])}">← {e(terug["tekst"])}</a>' if terug else ""
    extra_css = f'<link rel="stylesheet" href="{e(data["css"])}">' if data.get("css") else ""
    totaal = sum(telling.values())
    return f"""<!doctype html>
<html lang="{e(data.get('taal', 'nl'))}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(data['titel'])}</title>
<meta name="description" content="{e(data.get('intro', ''))}">
{extra_css}
<style>
  :root {{ --bg:#0e1310; --vlak:#151d18; --vlak2:#1b251f; --rand:#2a362e; --tekst:#e4e9e5; --zacht:#9aa7a0; --lijn:#34453a; }}
  body {{ margin:0; background:var(--bg); color:var(--tekst); font:16px/1.55 system-ui,-apple-system,"Segoe UI",sans-serif; }}
  .boom-main {{ max-width:1100px; margin:0 auto; padding:24px 20px 60px; }}
  .terug {{ color:var(--zacht); text-decoration:none; font-size:14px; }}
  h1 {{ font-size:clamp(28px,4vw,42px); margin:14px 0 8px; line-height:1.15; }}
  .intro {{ color:#cbd3ce; max-width:820px; font-size:17px; }}
  .balk {{ position:sticky; top:0; z-index:4; background:rgba(14,19,16,.95); backdrop-filter:blur(6px); padding:10px 0; margin:16px 0 8px;
           display:flex; flex-wrap:wrap; gap:8px; align-items:center; border-bottom:1px solid var(--rand); }}
  .balk input {{ flex:1 1 220px; background:var(--vlak); border:1px solid var(--rand); color:var(--tekst); border-radius:8px; padding:7px 10px; font-size:15px; }}
  .balk button {{ border:1px solid var(--rand); border-radius:20px; padding:4px 11px; font-size:13px; font-weight:700; cursor:pointer; }}
  .balk button.knop {{ background:var(--vlak2); color:var(--tekst); font-weight:500; }}
  .balk button.f[aria-pressed="false"] {{ opacity:.35; text-decoration:line-through; }}
  .st {{ display:inline-block; font-size:12px; font-weight:700; padding:1px 8px; border-radius:20px; margin-left:8px; white-space:nowrap; vertical-align:middle; }}
  {stcss}
  ul.boom, ul.boom ul {{ list-style:none; margin:0; padding-left:22px; position:relative; }}
  ul.boom {{ padding-left:0; }}
  ul.boom ul::before {{ content:""; position:absolute; left:8px; top:0; bottom:14px; border-left:2px solid var(--lijn); }}
  ul.boom ul > li {{ position:relative; }}
  ul.boom ul > li::before {{ content:""; position:absolute; left:-14px; top:19px; width:12px; border-top:2px solid var(--lijn); }}
  li.knop, li.knoop {{ margin:6px 0; }}
  li.knoop > details > summary, li.knoop > .kop {{ cursor:pointer; list-style:none; background:var(--vlak); border:1px solid var(--rand); border-radius:10px;
           padding:7px 12px 7px 26px; position:relative; display:block; }}
  li.blad > .kop {{ cursor:default; }}
  li.knoop > details > summary::-webkit-details-marker {{ display:none; }}
  li.knoop > details > summary::before, li.knoop.blad > .kop::before {{ content:""; position:absolute; left:10px; top:15px; width:9px; height:9px; border-radius:50%; }}
  li.knoop > details > summary::after {{ content:"▸"; position:absolute; right:12px; top:7px; color:var(--zacht); transition:transform .15s; }}
  li.knoop > details[open] > summary::after {{ transform:rotate(90deg); }}
  ul.boom > li.knoop > details > summary {{ font-size:18px; font-weight:700; background:var(--vlak2); }}
  .titel {{ font-weight:600; }}
  .keuze {{ color:#f2c46b; font-weight:800; margin-right:6px; }}
  li.is-keuze > details > summary {{ border-style:dashed; border-color:#6b5a2a; }}
  li.knoop p {{ margin:4px 0 2px 14px; color:#c3cbc6; font-size:14.5px; max-width:860px; }}
  .meta {{ margin:4px 0 4px 14px; display:flex; flex-wrap:wrap; gap:6px; }}
  .chip {{ font-size:12.5px; background:var(--vlak2); border:1px solid var(--rand); border-radius:6px; padding:1px 7px; color:#b9c4be; text-decoration:none; }}
  .chip.br {{ color:#8cc4ef; font-family:ui-monospace,monospace; }}
  .chip.ver {{ color:#f2c46b; }} .chip.mm {{ color:#9fd68a; }}
  a.chip:hover {{ border-color:#8cc4ef; }}
  li.verborgen {{ display:none; }}
  li.flits > details > summary, li.flits > .kop {{ outline:2px solid #f2c46b; outline-offset:2px; }}
  .overzicht {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(230px,1fr)); gap:10px; margin:18px 0 4px; }}
  .overzicht .tak {{ display:block; background:var(--vlak); border:1px solid var(--rand); border-radius:10px; padding:10px 12px; color:var(--tekst); text-decoration:none; }}
  .overzicht .tak:hover {{ border-color:#8cc4ef; }}
  .overzicht .tak b {{ display:block; font-size:15px; margin-bottom:4px; }}
  .overzicht .tak .st {{ margin:0 4px 0 0; }}
  .voet {{ margin-top:40px; color:var(--zacht); font-size:13px; border-top:1px solid var(--rand); padding-top:14px; }}
</style>
</head>
<body>
<main class="boom-main">
{terughtml}
<h1>{e(data['titel'])}</h1>
<p class="intro">{e(data.get('intro', ''))}</p>
{overzicht}
<div class="balk">
  <input id="zoek" type="search" placeholder="{e(L['zoek'])}" aria-label="{e(L['zoek'])}">
  <button class="knop" id="open">{e(L['alles_open'])}</button><button class="knop" id="dicht">{e(L['alles_dicht'])}</button>
  {filters}
</div>
<ul class="boom">{''.join(knoop(k, 0) for k in data['takken'])}</ul>
<p class="voet">{totaal} {e(L['knopen'])} · ⑂ = {e(L['keuze'])} · {e(L['gegenereerd'])} <code>{e(bron)}</code> {e(L['met'])} <code>{e(script)}</code>.</p>
</main>
<script>
(() => {{
  const items = [...document.querySelectorAll('li.knoop')];
  const aan = new Set({json.dumps([s for s in STATUS])});
  const zoek = document.getElementById('zoek');
  function toon() {{
    const q = zoek.value.trim().toLowerCase();
    // een knoop is zichtbaar als hij zelf past, of een afstammeling past
    items.slice().reverse().forEach(li => {{
      const eigen = aan.has(li.dataset.status) && (!q || li.textContent.toLowerCase().includes(q));
      const kind = [...li.querySelectorAll(':scope > details > ul > li')].some(c => !c.classList.contains('verborgen'));
      li.classList.toggle('verborgen', !(eigen || kind));
      if (q && kind) {{ const d = li.querySelector(':scope > details'); if (d) d.open = true; }}
    }});
  }}
  zoek.addEventListener('input', toon);
  document.querySelectorAll('button.f').forEach(b => b.addEventListener('click', () => {{
    const s = b.dataset.f; const nu = b.getAttribute('aria-pressed') === 'true';
    b.setAttribute('aria-pressed', String(!nu)); nu ? aan.delete(s) : aan.add(s); toon();
  }}));
  document.getElementById('open').onclick = () => document.querySelectorAll('ul.boom details').forEach(d => d.open = true);
  document.getElementById('dicht').onclick = () => document.querySelectorAll('ul.boom details').forEach(d => d.open = false);
  function ga(id) {{
    const li = document.getElementById(id); if (!li) return;
    let p = li.parentElement;
    while (p) {{ if (p.tagName === 'DETAILS') p.open = true; p = p.parentElement; }}
    const eigen = li.querySelector(':scope > details'); if (eigen) eigen.open = true;
    li.classList.remove('verborgen');
    li.scrollIntoView({{behavior: 'smooth', block: 'center'}});
    li.classList.add('flits'); setTimeout(() => li.classList.remove('flits'), 1800);
  }}
  document.addEventListener('click', ev => {{
    const a = ev.target.closest('a[data-naar]'); if (!a) return;
    ev.preventDefault(); history.replaceState(null, '', '#' + a.dataset.naar); ga(a.dataset.naar);
  }});
  if (location.hash) ga(decodeURIComponent(location.hash.slice(1)));
}})();
</script>
</body>
</html>
"""


def mermaid_tekst(s):
    return re.sub(r"[()\[\]{}<>\"`:;#'/]", " ", s).strip()


def markdown(data, ids, bron, script, md_map="."):
    L = LABELS[data.get("taal", "nl")]
    repo = data.get("repo")
    regels = [f"# {data['titel']}", "", data.get("intro", ""), ""]
    regels += [f"*{L['gegenereerd']} `{bron}` ({L['knopen']}: {len(ids)}); niet met de hand bewerken.*", ""]
    regels += [f"## {L['md_legenda']}", "",
               " · ".join(f"{EMOJI[s]} {L['status'][s]}" for s in STATUS) + f" · ⑂ {L['keuze']}", ""]
    regels += [f"## {L['md_kaart']}", "", "```mermaid", "mindmap", f"  root(({mermaid_tekst(data.get('kort', data['titel']))}))"]
    for k in data["takken"]:
        regels.append(f"    {mermaid_tekst(k['titel'])}")
        for c in k.get("kinderen", []):
            regels.append(f"      {EMOJI[c['status']]} {mermaid_tekst(c['titel'])}")
    regels += ["```", "", f"## {L['md_boom']}", ""]

    def rij(k, diepte):
        keuze = "⑂ " if k.get("soort") == "keuze" else ""
        extra = []
        krepo = k.get("_repo", repo)
        if k.get("branch"):
            b = k["branch"]
            extra.append(f"[`{b}`]({krepo}/tree/{b})" if krepo else f"`{b}`")
        if k.get("doc"):
            d = k["doc"]
            if d.startswith(("http", "/")):
                doel = d
            elif "_repo" in k:
                doel = f"{k['_repo']}/blob/main/{d}"
            else:
                doel = os.path.relpath(d, md_map)
            extra.append(f"[{L['doc']}]({doel})")
        if k.get("vereist"):
            extra.append(f"{L['vereist']}: " + ", ".join(ids[v]["titel"] for v in k["vereist"]))
        tekst = f" — {k['tekst']}" if k.get("tekst") else ""
        staart = f" ({'; '.join(extra)})" if extra else ""
        regels.append(f"{'  ' * diepte}- {EMOJI[k['status']]} {keuze}**{k['titel']}**{tekst}{staart}")
        for c in k.get("kinderen", []):
            rij(c, diepte + 1)

    for k in data["takken"]:
        regels.append(f"### {EMOJI[k['status']]} {k['titel']}")
        regels.append("")
        if k.get("tekst"):
            regels += [k["tekst"], ""]
        for c in k.get("kinderen", []):
            rij(c, 0)
        regels.append("")
    regels += [f"## {L['md_bijdragen']}", "", L["md_bijdragen_tekst"].format(bron=bron, script=script), ""]
    return "\n".join(regels)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("bron")
    ap.add_argument("--html")
    ap.add_argument("--md")
    ap.add_argument("--script", default=sys.argv[0])
    a = ap.parse_args()
    data = laad(a.bron)
    ids = controleer(data)
    if a.html:
        open(a.html, "w", encoding="utf-8").write(html_pagina(data, ids, a.bron, a.script))
    if a.md:
        open(a.md, "w", encoding="utf-8").write(markdown(data, ids, a.bron, a.script, os.path.dirname(a.md) or "."))
    print(f"{len(ids)} knopen", file=sys.stderr)


if __name__ == "__main__":
    main()
