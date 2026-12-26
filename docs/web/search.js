// The search box and the menu of the reference's pages. A number of up to four hexadecimal digits finds registers, and so does a name or its start
// (UART0_BAUD, uart0); words find sections and registers.
const root = document.querySelector('script[data-root]').dataset.root;
const box = document.getElementById('search'), list = document.getElementById('found');
let index, chosen = 0;

const load = () => index ??= fetch(`${root}/search.json`).then(r => {
    if (!r.ok) throw new Error(r.status);
    return r.json();
}).catch(() => { index = undefined; return null; });

function find(entries, text) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    const number = words.length === 1 && /^(0x)?[0-9a-f]{2,4}$/.test(words[0]) ? words[0].replace('0x', '') : null;
    const found = [];
    for (const e of entries) {
        if (number && e.n) {
            const n = e.n.find(n => n === number) ?? e.n.find(n => n.startsWith(number));
            if (n) { found.push([n === number ? 0 : 1, e, n]); continue; }
        }
        if (words.length === 1 && e.m) {
            const name = words[0].toUpperCase(), at = e.m.indexOf(name), i = at >= 0 ? at : e.m.findIndex(m => m.startsWith(name));
            if (i >= 0) { found.push([at >= 0 ? 0 : 1, e, e.n[i]]); continue; }
        }
        const title = (e.h ?? '').toLowerCase(), all = `${e.p ?? ''} ${title} ${e.t}`.toLowerCase();
        if (words.every(w => all.includes(w))) found.push([words.every(w => title.includes(w)) ? 2 : e.n ? 4 : 3, e, e.n?.[0]]);
    }
    return found.sort((a, b) => a[0] - b[0]).slice(0, 40);
}

function line(tag, text) {
    const t = document.createElement(tag);
    t.textContent = text;
    return t;
}
/** The part of a text around the first word found. */
function around(text, words) {
    const at = Math.max(0, text.toLowerCase().indexOf(words.toLowerCase().split(/\s+/)[0]) - 30);
    return (at ? '…' : '') + text.slice(at, at + 160);
}

async function show() {
    const text = box.value.trim();
    if (text.length < 2) { list.hidden = true; return; }
    const entries = await load();
    if (text !== box.value.trim()) return;
    list.replaceChildren();
    const found = entries ? find(entries, text) : [];
    if (!found.length) {
        const li = line('li', entries ? 'Nothing found. Try a register number or name, or one word.' : 'The search index could not be loaded. Reload the page to try again.');
        li.className = 'none';
        list.append(li);
    }
    for (const [, e, n] of found) {
        const li = document.createElement('li'), a = document.createElement('a');
        a.href = `${root}/${n ? e.u.replace(/#.*/, `#r-${n}`) : e.u}`;
        a.append(line('b', n ? `Register ${n} ${e.m?.[e.n.indexOf(n)] ?? ''}` : e.h === e.p ? e.h : `${e.p}: ${e.h}`), line('span', n && !e.t.toLowerCase().includes(text.toLowerCase()) ? e.t : around(e.t, text)));
        a.addEventListener('click', () => { list.hidden = true; });
        li.append(a);
        list.append(li);
    }
    list.hidden = false;
    choose(0);
}
function choose(n) {
    const all = list.querySelectorAll('a');
    all[chosen]?.classList.remove('on');
    chosen = Math.min(Math.max(n, 0), all.length - 1);
    all[chosen]?.classList.add('on');
    all[chosen]?.scrollIntoView({ block: 'nearest' });
}

box.addEventListener('focus', load);
box.addEventListener('input', show);
box.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); choose(chosen + (e.key === 'ArrowDown' ? 1 : -1)); }
    else if (e.key === 'Enter') list.querySelectorAll('a')[chosen]?.click();
    else if (e.key === 'Escape') { list.hidden = true; box.blur(); }
});
document.addEventListener('click', e => { if (!e.target.closest('.search')) list.hidden = true; });
document.addEventListener('keydown', e => {
    if (e.key === '/' && !e.target.closest('input')) { e.preventDefault(); box.focus(); box.select(); }
});
// emu/serve.py, on this computer only: reload when a file changes
if (['127.0.0.1', 'localhost'].includes(location.hostname)) {
    let first;
    new EventSource('/__reload').onmessage = e => { if (e.data !== (first ??= e.data)) location.reload(); };
}
const button = document.getElementById('menubutton'), menu = document.getElementById('menu');
button.addEventListener('click', () => button.setAttribute('aria-expanded', menu.classList.toggle('open')));
