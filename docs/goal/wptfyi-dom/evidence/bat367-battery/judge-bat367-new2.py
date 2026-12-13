#!/usr/bin/env python3
"""bat367 NEW2 terminal judge: BASE vs NEW2 (fixed tree + k367.2 PI guard).

Expectations vs BASE:
  dp:  identical to NEW1 shape — 34 F2P (pending-text 22 + six stream pages x2),
       zero P2F/newF, Timeout multiset identical.
  tt/san: byte-identical.
  wc:  identical modulo known wobble families.
  dom: F multiset = BASE minus the PI mutation row (F->P), zero newF; P jitter
       confined to known Range-mutations truncation family; T identical.
  zz-* contamination: zero rows both arms (probe swept before dom leg).
"""
import re
import sys
from collections import Counter
from pathlib import Path

W = Path('/tmp/k367b-work')
LEGS = ['dp', 'tt', 'san', 'wc', 'dom']
LINE = re.compile(r'^(Pass|Fail|Timeout) (\S+) :: (.*)$')


def extract(path):
    c = Counter()
    total = 0
    if not path.exists():
        return c, 0
    for line in path.read_text(encoding='utf-8', errors='replace').splitlines():
        m = LINE.match(line)
        if m:
            c[(m.group(2), m.group(1))] += 1
            total += 1
    return c, total


def multiset_sub(a, b):
    r = Counter(a)
    r.subtract(b)
    return Counter({k: v for k, v in r.items() if v > 0})


def dump(tag, cc, keys, label):
    for (page, _), n in sorted(cc.items()):
        if (page, ) and label:
            print(f'  {tag} x{n} {page}')


fails = 0
verdict = []

for leg in LEGS:
    base_c, base_n = extract(W / f'bat367-base-{leg}.log')
    new_c, new_n = extract(W / f'bat367-new2-{leg}.log')
    if base_n == 0 or new_n == 0:
        print(f'[{leg}] MISSING DATA base_rows={base_n} new2_rows={new_n} -- FAIL')
        fails += 1
        continue
    bp = sum(v for (p, s), v in base_c.items() if s == 'Pass')
    bf = sum(v for (p, s), v in base_c.items() if s == 'Fail')
    bt = sum(v for (p, s), v in base_c.items() if s == 'Timeout')
    np_ = sum(v for (p, s), v in new_c.items() if s == 'Pass')
    nf = sum(v for (p, s), v in new_c.items() if s == 'Fail')
    nt = sum(v for (p, s), v in new_c.items() if s == 'Timeout')
    print(f'[{leg}] base {bp}P/{bf}F/{bt}T  new2 {np_}P/{nf}F/{nt}T  '
          f'dP={np_-bp:+d} dF={nf-bf:+d} dT={nt-bt:+d}')

    f2p = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Fail'},
                       {k: v for k, v in new_c.items() if k[1] == 'Fail'})
    newf = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Fail'},
                        {k: v for k, v in base_c.items() if k[1] == 'Fail'})
    for (page, _), n in sorted(f2p.items()):
        print(f'  F2P x{n} {page}')
    for (page, _), n in sorted(newf.items()):
        print(f'  newF x{n} {page}')

    t2ok = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Timeout'},
                        {k: v for k, v in new_c.items() if k[1] == 'Timeout'})
    newt = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Timeout'},
                        {k: v for k, v in base_c.items() if k[1] == 'Timeout'})
    for (page, _), n in sorted(t2ok.items()):
        print(f'  T2OK x{n} {page}')
    for (page, _), n in sorted(newt.items()):
        print(f'  newT x{n} {page}')

    pdp = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Pass'},
                       {k: v for k, v in base_c.items() if k[1] == 'Pass'})
    pdn = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Pass'},
                       {k: v for k, v in new_c.items() if k[1] == 'Pass'})
    for (page, _), n in sorted(pdp.items()):
        print(f'  dP+ x{n} {page}')
    for (page, _), n in sorted(pdn.items()):
        print(f'  dP- x{n} {page}')

    # contamination tripwire: differential zz presence = FAIL (my probes leaking
    # into one arm). Standing zz pages present identically in both arms = inert
    # corpus content (k368 precedent: 双臂恒等剔除记账) — list as STANDING-ZZ.
    zz_base = {k: v for k, v in base_c.items() if k[0].split('/')[-1].startswith('zz-')}
    zz_new = {k: v for k, v in new_c.items() if k[0].split('/')[-1].startswith('zz-')}
    zz_diff = multiset_sub(zz_base, zz_new) + multiset_sub(zz_new, zz_base)
    for (page, status), n in sorted(zz_diff.items()):
        print(f'  CONTAMINATION differential zz row x{n} ({status}): {page} -- FAIL')
        fails += 1
    if zz_base or zz_new:
        pages = sorted({k[0] for k in list(zz_base) + list(zz_new)})
        print(f'  STANDING-ZZ (both-arm identical, 剔除记账): {pages}')

print('JUDGE-INPUT-CHECK', 'FAIL' if fails else 'OK')
sys.exit(1 if fails else 0)
