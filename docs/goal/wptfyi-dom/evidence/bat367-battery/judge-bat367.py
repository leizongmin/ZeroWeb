#!/usr/bin/env python3
"""bat367 battery judge: per-leg BASE vs NEW page-keyed status multiset comm.

Same protocol as k368 judge (page key = statusline token 2; Timeout rows included
wholesale). Expectations:
  dp:  stream-html-pending-text.html 22 rows F->P, zero newF/other drift.
       (BASE face 1P/25F on that page -> NEW 23P/3F)
  tt/san: byte-identical (F multiset comm both ways empty; P identical).
  wc:  identity modulo known wobble families (page-budget truncation, wholesale
       Timeout lottery).
  dom: F multiset identical modulo known noise (Range-mutations truncation jitter,
       interface-objects wholesale Timeout wobble).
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


fails = 0

for leg in LEGS:
    base_c, base_n = extract(W / f'bat367-base-{leg}.log')
    new_c, new_n = extract(W / f'bat367-new-{leg}.log')
    if base_n == 0 or new_n == 0:
        print(f'[{leg}] MISSING DATA base_rows={base_n} new_rows={new_n} -- FAIL')
        fails += 1
        continue
    bp = sum(v for (p, s), v in base_c.items() if s == 'Pass')
    bf = sum(v for (p, s), v in base_c.items() if s == 'Fail')
    bt = sum(v for (p, s), v in base_c.items() if s == 'Timeout')
    np_ = sum(v for (p, s), v in new_c.items() if s == 'Pass')
    nf = sum(v for (p, s), v in new_c.items() if s == 'Fail')
    nt = sum(v for (p, s), v in new_c.items() if s == 'Timeout')
    print(f'[{leg}] base {bp}P/{bf}F/{bt}T  new {np_}P/{nf}F/{nt}T  '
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

    pdelta = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Pass'},
                          {k: v for k, v in base_c.items() if k[1] == 'Pass'})
    pdelta_neg = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Pass'},
                              {k: v for k, v in new_c.items() if k[1] == 'Pass'})
    for (page, _), n in sorted(pdelta.items()):
        print(f'  dP+ x{n} {page}')
    for (page, _), n in sorted(pdelta_neg.items()):
        print(f'  dP- x{n} {page}')

    # contamination tripwires: zz-* probe pages must be absent both arms
    for tag, cc in (('base', base_c), ('new', new_c)):
        for (page, _), v in cc.items():
            if page.split('/')[-1].startswith('zz-'):
                print(f'  CONTAMINATION zz page in {tag}: {page} -- FAIL')
                fails += 1

print('JUDGE-INPUT-CHECK', 'FAIL' if fails else 'OK')
sys.exit(1 if fails else 0)
