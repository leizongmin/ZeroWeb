#!/usr/bin/env python3
"""k368 battery judge: per-leg BASE vs NEW page-keyed status multiset comm.

Status lines in runner logs are flat "Pass|Fail|Timeout page :: test".
Page key = token 2 (authoritative page path; memory: statusline token, not
message-internal .html search). zz-k367-* probe pages are constant-F by design:
excluded from delta accounting but checked for arm-constant counts (contamination
tripwire). zz-k368-* pages must be ABSENT (swept pre-launch).
Timeout rows are included wholesale (memory: ^Fail comm blind to page Timeout).
"""
import re
import sys
from collections import Counter
from pathlib import Path

W = Path('/tmp/k368-work')
LEGS = ['dp', 'tt', 'san', 'wc', 'dom']
LINE = re.compile(r'^(Pass|Fail|Timeout) (\S+) :: (.*)$')


def extract(path):
    """Return (by_page Counter[(page,status)->n], raw_lines)."""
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
    """Counter a - b clipped at 0: rows in a not covered by b."""
    r = Counter(a)
    r.subtract(b)
    return Counter({k: v for k, v in r.items() if v > 0})


fails = 0

for leg in LEGS:
    base_c, base_n = extract(W / f'k368-base-{leg}.log')
    new_c, new_n = extract(W / f'k368-new-{leg}.log')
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

    # F multiset comm (bidirectional)
    f2p = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Fail'},
                       {k: v for k, v in new_c.items() if k[1] == 'Fail'})
    newf = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Fail'},
                        {k: v for k, v in base_c.items() if k[1] == 'Fail'})
    for (page, _), n in sorted(f2p.items()):
        print(f'  F2P x{n} {page}')
    for (page, _), n in sorted(newf.items()):
        print(f'  newF x{n} {page}')

    # Timeout multiset comm (wholesale-page-timeout blindness cover)
    t2ok = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Timeout'},
                        {k: v for k, v in new_c.items() if k[1] == 'Timeout'})
    newt = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Timeout'},
                        {k: v for k, v in base_c.items() if k[1] == 'Timeout'})
    for (page, _), n in sorted(t2ok.items()):
        print(f'  T2OK x{n} {page}')
    for (page, _), n in sorted(newt.items()):
        print(f'  newT x{n} {page}')

    # Pass delta pages (informational, catch silent pass-count shifts)
    pdelta = multiset_sub({k: v for k, v in new_c.items() if k[1] == 'Pass'},
                          {k: v for k, v in base_c.items() if k[1] == 'Pass'})
    pdelta_neg = multiset_sub({k: v for k, v in base_c.items() if k[1] == 'Pass'},
                              {k: v for k, v in new_c.items() if k[1] == 'Pass'})
    for (page, _), n in sorted(pdelta.items()):
        print(f'  dP+ x{n} {page}')
    for (page, _), n in sorted(pdelta_neg.items()):
        print(f'  dP- x{n} {page}')

    # probe contamination tripwires
    for (page, _), v in list(base_c.items()) + list(new_c.items()):
        if page.startswith('zz-k368-'):
            print(f'  CONTAMINATION zz-k368 page present: {page} -- FAIL')
            fails += 1
    b7 = {k: v for k, v in base_c.items() if k[0].startswith('zz-k367-')}
    n7 = {k: v for k, v in new_c.items() if k[0].startswith('zz-k367-')}
    if multiset_sub(Counter(b7), Counter(n7)) or multiset_sub(Counter(n7), Counter(b7)):
        print('  zz-k367 probe rows differ between arms -- EXCLUDE+FLAG')
        fails += 1

print('JUDGE-INPUT-CHECK', 'FAIL' if fails else 'OK')
sys.exit(1 if fails else 0)
