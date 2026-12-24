#!/usr/bin/env python3
"""List the texts the app shows that have no Malay line in crates/sa-kit/src/bm.tsv."""
import re, glob, sys, os
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
have = {l.split('\t')[0] for l in open('crates/sa-kit/src/bm.tsv', encoding='utf8').read().splitlines()}
out = {}
LIT = r'"((?:[^"\\]|\\.)*)"'
def add(t, f):
    t = re.sub(r'\\\n\s*', '', t).replace('\\"', '"').replace('\\n', '\n')
    if '\n' not in t and re.search('[A-Za-z]{2}', t) and t not in have: out.setdefault(t, f)
for f in sorted(glob.glob('crates/*/src/**/*.rs', recursive=True) + glob.glob('apps/*/src/*.rs')):
    if 'tests' in os.path.basename(f) or '/sa-fdx/' in f and 'not_carried' not in open(f).read(): continue
    s = open(f, encoding='utf8').read().split('#[cfg(test)]')[0]
    for m in re.finditer(r'\btrf?\(\s*' + LIT, s): add(m.group(1), f)
    for m in re.finditer(r'\bmany\([^"]*?' + LIT + r'\s*,\s*' + LIT, s): add(m.group(1), f); add(m.group(2), f)
    # tr(if a { "x" } else { "y" }) and tr(match ...)
    for m in re.finditer(r'\btrf?\(\s*(?:if|match)\b(.{0,700}?)\}\s*[,)]', s, re.S):
        for x in re.finditer(LIT, m.group(1)): add(x.group(1), f)
    if f.endswith('menu.rs') and 'apps/' in f:
        for m in re.finditer(r'Some\(\(' + LIT, s): add(m.group(1), f)
    # names handed to tr() by the screens
    for m in re.finditer(r'fn (?:name|detail|label|what|title)\(.{0,1500}?\n    \}', s, re.S):
        for x in re.finditer(r'=>\s*' + LIT, m.group(0)): add(x.group(1), f)
only = sys.argv[1:]
for t, f in out.items():
    if not only or any(o in f for o in only): print(t)
