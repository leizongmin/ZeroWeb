#!/usr/bin/env python3
"""k380br2 dp 电池 A/B 判读（接管席修正形）：
- 记账键=(page,subtest)，状态多重集对账；zz 已 sweep 出语料（无剔除分支）。
- 真回归门：NEW-F＝(page,sub) 锚非Fail→刀Fail/Timeout；P2F＝锚 Pass∩刀 Fail 双键交集。
- Timeout 多重集恒等；整页死亡检测＝锚有 verdict 行而刀全缺（含 Timeout 盲区）。
- orphan=0（verdict 行页必须出现在 ZWRT-PAGE 清单）。
约定：anchor=binB（stash 净树）、knife=binA（现树刀）。
"""
import collections
import sys

ANCHOR = sys.argv[1] if len(sys.argv) > 1 else "/tmp/k380br2/anchor-dp.log"
KNIFE = sys.argv[2] if len(sys.argv) > 2 else "/tmp/k380br2/knife-dp.log"
STATUSES = ("Pass", "Fail", "Timeout")


def parse(path):
    verdicts = collections.Counter()          # (status, page, subtest) 多重集
    manifest = set()
    orphans = []
    page_lines = collections.Counter()        # page -> verdict 行数
    with open(path, "rb") as f:
        data = f.read().decode("utf-8", errors="replace")
    for line in data.splitlines():
        if line.startswith("ZWRT-PAGE "):
            manifest.add(line[len("ZWRT-PAGE "):].strip())
            continue
        parts = line.split(" ", 2)
        if len(parts) >= 2 and parts[0] in STATUSES:
            status = parts[0]
            if status == "Timeout" or " :: " not in line:
                page, sub = parts[1], ""
            else:
                page = line.split(" :: ", 1)[0].split(" ", 1)[1]
                sub = line.split(" :: ", 1)[1]
            verdicts[(status, page, sub)] += 1
            page_lines[page] += 1
            if page not in manifest:
                orphans.append((status, page))
    return verdicts, manifest, orphans, page_lines


def main():
    va, ma, oa, la = parse(ANCHOR)
    vk, mk, ok, lk = parse(KNIFE)
    for tag, o, m in (("anchor", oa, ma), ("knife", ok, mk)):
        print(f"orphan[{tag}]={len(o)}  manifest-pages={len(m)}")
        for st, pg in o[:5]:
            print(f"  ORPHAN {st} {pg}")

    def by_key(v):
        d = collections.defaultdict(collections.Counter)
        for (s, pg, sub), n in v.items():
            d[(pg, sub)][s] += n
        return d

    da, dk = by_key(va), by_key(vk)
    pa = sum(n for (s, _, _), n in va.items() if s == "Pass")
    fa = sum(n for (s, _, _), n in va.items() if s == "Fail")
    ta = sum(n for (s, _, _), n in va.items() if s == "Timeout")
    pk = sum(n for (s, _, _), n in vk.items() if s == "Pass")
    fk = sum(n for (s, _, _), n in vk.items() if s == "Fail")
    tk = sum(n for (s, _, _), n in vk.items() if s == "Timeout")
    print(f"anchor: P={pa} F={fa} T={ta}  keys={len(da)}")
    print(f"knife : P={pk} F={fk} T={tk}  keys={len(dk)}")
    print(f"DELTA : dP={pk-pa} dF={fk-fa} dT={tk-ta}")

    # 真回归门
    p2f, n2f, t2f = [], [], []
    f2p = []
    for key in set(da) | set(dk):
        sa, sk = da.get(key, collections.Counter()), dk.get(key, collections.Counter())
        # 状态聚合（多重集取主状态：多行同键时按计数聚合口径简化为逐状态计数）
        a_fail = sa["Fail"] + sa["Timeout"]
        k_fail = sk["Fail"] + sk["Timeout"]
        if sa["Pass"] and k_fail:
            p2f.append((key, dict(sa), dict(sk)))
        elif not a_fail and k_fail:
            (n2f if sk["Fail"] else t2f).append((key, dict(sk)))
        if a_fail and sk["Pass"] and not k_fail:
            f2p.append((key, dict(sa), dict(sk)))
    print(f"P2F(true regression, anchor Pass & knife Fail/Timeout)={len(p2f)}")
    print(f"NEW-F(anchor non-Fail -> knife Fail)={len(n2f)}")
    print(f"NEW-T(anchor non-Fail -> knife Timeout)={len(t2f)}")
    print(f"F2P/F2T(gone-F)={len(f2p)}")

    def dump(label, items, n=30):
        if items:
            print(f"--- {label} (≤{n})")
            for row in items[:n]:
                key, *rest = row
                s = " | ".join(f"{k}:{v}" for d in rest for k, v in d.items())
                print(f"  {key[0]} :: {key[1][:80]}  [{s}]")

    dump("P2F", p2f)
    dump("NEW-F", n2f)
    dump("NEW-T", t2f)
    dump("GONE-F (fixed)", f2p, n=40)

    # Timeout 多重集恒等
    ta_set = collections.Counter({k: v for k, v in va.items() if k[0] == "Timeout"})
    tk_set = collections.Counter({k: v for k, v in vk.items() if k[0] == "Timeout"})
    print(f"Timeout-multiset-identical={ta_set == tk_set}")
    if ta_set != tk_set:
        print("  anchor-only T:", {f'{k[1]}::{k[2][:50]}': v for k, v in (ta_set - tk_set).items()})
        print("  knife-only T :", {f'{k[1]}::{k[2][:50]}': v for k, v in (tk_set - ta_set).items()})

    # 整页死亡：锚有 verdict 行、刀零行
    dead = [pg for pg in set(la) if lk.get(pg, 0) == 0]
    print(f"page-dead-in-knife={len(dead)}")
    for pg in dead[:10]:
        print(f"  DEAD {pg} (anchor lines={la[pg]})")
    # 页集 comm
    pages_a, pages_k = set(la), set(lk)
    only_a = sorted(pages_a - pages_k)
    only_k = sorted(pages_k - pages_a)
    print(f"pages only-in-anchor={len(only_a)} only-in-knife={len(only_k)}")
    for pg in only_a[:8]:
        print(f"  ONLY-A {pg}")
    for pg in only_k[:8]:
        print(f"  ONLY-K {pg}")


main()
