#!/usr/bin/env python3
"""Makes web pages of the hardware reference (docs/hardware/*.md), for the project's site: https://code.jonathanperret.net/vision-print-cam/hardware/ .

    build.py OUT        (needs: pip install -r docs/web/requirements.txt)

The Markdown files stay the only source. A link from one to another becomes a link between the pages; one to anything else of the repository goes to
GitHub, but a file of docs/hardware that is not a page (the registers' source and the assembler's include file), which is copied beside the pages.
Stops at a link or a heading that does not exist, at a page that the README does not name (the menu is made from its links), and when
tools/registers.py finds the registers' names, or a file written from them, out of step with their source.
Each register's row in registers.html has the address #r-NUMBER; search.json has the rows, with the registers' names, and the sections, for search.js."""
import html
import json
import os
import re
import shutil
import sys
from pathlib import Path

from markdown_it import MarkdownIt

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SOURCE = ROOT / 'docs/hardware'
GITHUB = 'https://github.com/jonathanperret/vision-print-cam'
GROUPS = {'soc': 'The chip', 'camera': 'The camera', '': 'Reference'}

sys.path.insert(0, str(ROOT / 'tools'))
import registers                        # noqa: E402  (tools/registers.py)

problems = []
files = set()                           # of docs/hardware, linked to and not pages: copied


def slug(text, taken):
    """The address GitHub gives a heading, so that links work in both places."""
    s = re.sub(r'[^\w\- ]', '', text.strip().lower()).replace(' ', '-')
    n = taken.get(s, 0)
    taken[s] = n + 1
    return f'{s}-{n}' if n else s


def plain(inline):
    return ''.join(t.content if t.type in ('text', 'code_inline') else ' ' if t.type == 'softbreak' else '' for t in inline.children)


def numbers(cell):
    """The registers of a row's first cell: `8840`; `83c0`–`83cc` is every fourth one."""
    found = []
    for a, b in re.findall(r'`([0-9a-f]{4})`(?:\s*[–-]\s*`([0-9a-f]{4})`)?', cell):
        found += [f'{n:04x}' for n in range(int(a, 16), int(b, 16) + 1, 4)] if b else [a]
    return found


class Page:
    def __init__(self, path):
        self.path = path
        self.name = path.relative_to(SOURCE).as_posix()
        self.out = 'index.html' if self.name == 'README.md' else self.name[:-3] + '.html'
        self.tokens = MarkdownIt('commonmark', {'html': False}).enable('table').parse(path.read_text())
        self.ids, self.headings, self.sections, self.rows = set(), [], [], []
        taken, section, cells, row = {}, None, None, None
        for i, t in enumerate(self.tokens):
            if t.type == 'heading_open':
                text = plain(self.tokens[i + 1])
                t.attrs['id'] = slug(text, taken)
                self.headings.append((int(t.tag[1]), text, t.attrs['id']))
                section = [text, t.attrs['id'], []]
                self.sections.append(section)
            elif t.type == 'tr_open':
                row, cells = t, []
            elif t.type == 'inline':
                if section and plain(t) != section[0]:
                    section[2].append(plain(t))
                if cells is not None:
                    cells.append(t)
            elif t.type == 'tr_close':
                if self.name == 'soc/registers.md' and cells and (found := numbers(cells[0].content)):
                    new = [n for n in found if f'r-{n}' not in self.ids]
                    self.ids.update(f'r-{n}' for n in new)
                    if new:
                        row.attrs['id'] = f'r-{new[0]}'
                        cells[0].meta['anchors'] = new[1:]
                    self.rows.append((found, plain(cells[2]) if len(cells) > 2 else ''))
                cells = None
        self.title = self.headings[0][1]
        self.short = 'About' if self.name == 'README.md' else self.title     # in the menu, the search and links
        self.ids.update(h[2] for h in self.headings)


def relative(page, target):
    return os.path.relpath(target, Path(page.out).parent)


def link(page, href, pages):
    if re.match(r'[a-z]+:', href):
        return href
    where, _, anchor = href.partition('#')
    path = (page.path.parent / where).resolve() if where else page.path
    if path in pages:
        target = pages[path]
        if anchor and anchor not in target.ids:
            problems.append(f'{page.name}: no heading #{anchor} in {target.name}')
        return (relative(page, target.out) if where else '') + ('#' + anchor if anchor else '')
    if not path.is_relative_to(ROOT) or not path.exists():
        problems.append(f'{page.name}: {href} does not exist')
        return href
    if path.suffix in ('.inc', '.toml') and path.is_relative_to(SOURCE):
        files.add(path)
        return relative(page, path.relative_to(SOURCE).as_posix())
    kind = 'tree' if path.is_dir() else 'blob'
    return f'{GITHUB}/{kind}/main/{path.relative_to(ROOT).as_posix()}' + ('#' + anchor if anchor else '')


def body(page, pages):
    md = MarkdownIt('commonmark', {'html': False}).enable('table')
    for t in page.tokens:
        for i, c in enumerate(t.children or []):
            if c.type == 'link_open':
                name, _, anchor = c.attrs['href'].partition('#')
                target, text = pages.get((page.path.parent / name).resolve()), t.children[i + 1]
                c.attrs['href'] = link(page, c.attrs['href'], pages)
                if target and text.content.endswith('.md'):     # a file's name: here the pages have titles
                    text.content = target.short
            elif c.type == 'text' and page.name == 'soc/registers.md':
                c.content = re.sub(r'\b([RBSP]) (rw|r|w)\b', '\\1\u00a0\\2', c.content)
    rules = md.renderer.rules
    rules['table_open'] = lambda *_: '<div class="wide"><table>\n'
    rules['table_close'] = lambda *_: '</table></div>\n'
    inline = md.renderer.renderInline

    def with_anchors(tokens, i, options, env):
        return ''.join(f'<span id="r-{n}"></span>' for n in tokens[i].meta.get('anchors', [])) + inline(tokens[i].children, options, env)

    out = []
    for i, t in enumerate(page.tokens):            # as the renderer does, with the anchors of the registers that share a row
        out.append(with_anchors(page.tokens, i, md.options, {}) if t.type == 'inline' else md.renderer.render([t], md.options, {}))
    text = ''.join(out)
    return re.sub(r'<h([23]) id="([^"]+)">(.*?)</h\1>', r'<h\1 id="\2">\3 <a class="here" href="#\2" aria-label="Link to this section">#</a></h\1>', text, flags=re.S)


def menu(page, order):
    out, group = [], None
    for p in order:
        g = p.name.rpartition('/')[0]
        if g != group:
            out.append(('</ul>' if group is not None else '') + f'<h2>{GROUPS[g]}</h2><ul>')
            group = g
        now = ' aria-current="page"' if p is page else ''
        out.append(f'<li><a href="{relative(page, p.out)}"{now}>{html.escape(p.short)}</a></li>')
    return ''.join(out) + f'</ul><h2>The project</h2><ul><li><a href="{relative(page, "..")}/">Emulator</a></li><li><a href="{GITHUB}">Source on GitHub</a></li></ul>'


def main(out):
    known, wrong = registers.load()
    wrong = registers.check(known, wrong)
    wrong += [f'{path.relative_to(ROOT)} is not what the source gives: run  python3 tools/registers.py write'
              for path, text in registers.generated(known).items() if not path.exists() or path.read_text() != text]
    if wrong:
        sys.exit('\n'.join(wrong))
    names = {f'{r.number:04x}': r.name for r in known}
    pages = {p: Page(p) for p in sorted(SOURCE.rglob('*.md'))}
    first = pages[SOURCE / 'README.md']
    order = [first]
    for t in first.tokens:
        for c in t.children or []:
            if c.type == 'link_open':
                p = pages.get((SOURCE / c.attrs['href'].partition('#')[0]).resolve())
                if p and p not in order:
                    order.append(p)
    problems.extend(f'{p.name}: the README has no link to it' for p in pages.values() if p not in order)
    rank = {g: i for i, g in enumerate(['', 'soc', 'camera'])}
    last = [p for p in order if '/' not in p.name and p is not first]
    order = [first, *last, *sorted((p for p in order if '/' in p.name), key=lambda p: rank[p.name.split('/')[0]])]
    template = (HERE / 'page.html').read_text()
    if out.exists():
        shutil.rmtree(out)
    for p in order:
        contents = ''.join(f'<li><a href="#{i}">{html.escape(t)}</a></li>' for level, t, i in p.headings if level == 2)
        fill = {
            'TITLE': html.escape(p.title if p is first else f'{p.title} – hardware reference, camera 211646'), 'ROOT': relative(p, '.'), 'MENU': menu(p, order),
            'CONTENTS': f'<nav class="contents" aria-label="On this page"><h2>On this page</h2><ul>{contents}</ul></nav>' if contents.count('<li>') > 1 else '',
            'SOURCE': f'{GITHUB}/blob/main/docs/hardware/{p.name}', 'BODY': body(p, pages),
        }
        text = re.sub(r'\{\{(\w+)\}\}', lambda m: fill[m[1]], template)
        (out / p.out).parent.mkdir(parents=True, exist_ok=True)
        (out / p.out).write_text(text)
    index = [{'n': found, 'm': [names[n] for n in found], 't': text, 'u': f'soc/registers.html#r-{found[0]}'} for p in order for found, text in p.rows]
    for p in order:
        if p.name != 'soc/registers.md':
            index += [{'p': p.short, 'h': p.short if h == p.title else h, 't': ' '.join(text), 'u': f'{p.out}#{i}'} for h, i, text in p.sections]
    (out / 'search.json').write_text(json.dumps(index, ensure_ascii=False, separators=(',', ':')))
    for f in 'reference.css', 'search.js':
        shutil.copy(HERE / f, out)
    for f in files:
        shutil.copy(f, out / f.relative_to(SOURCE))
    if problems:
        sys.exit('\n'.join(problems))
    print(f'{len(order)} pages, {sum(len(e["n"]) for e in index if "n" in e)} registers, {len(index)} places to search')


if __name__ == '__main__':
    main(Path(sys.argv[1]).resolve())
