#!/usr/bin/env python3
"""k381 dp 电池 A/B 判读（电池协议）：剔 zz-* 记账、(status,page,subtest) 多重集 comm、
Timeout 多重集恒等、orphan=0 门、NEW-F=0/P2F=0 门。只读 /tmp/dombat 下两腿 log。"""
import collections
import sys

LOGS = {"A": "/tmp/dombat/dp-v1-A.log", "B": "/tmp/dombat/dp-B-rev1.log"}
STATUSES = ("Pass", "Fail", "Timeout")


def parse(path):
    verdicts = collections.Counter()  # (status, page, subtest) multiset
    manifest = set()
    orphans = []
    raw_status = collections.Counter()
    with open(path, "rb") as f:
        data = f.read().decode("utf-8", errors="replace")
    for line in data.splitlines():
        if line.startswith("ZWRT-PAGE "):
            manifest.add(line[len("ZWRT-PAGE "):].strip())
            continue
        parts = line.split(" ", 2)
        if len(parts) >= 2 and parts[0] in STATUSES:
            status, rest = parts[0], parts[1]
            if status == "Timeout" or " :: " not in line:
                page, sub = rest, ""
            else:
                page = line.split(" :: ", 1)[0].split(" ", 1)[1]
                sub = line.split(" :: ", 1)[1]
            verdicts[(status, page, sub)] += 1
            raw_status[status] += 1
            if page not in manifest:
                orphans.append((status, page))
    return verdicts, manifest, orphans, raw_status


def main():
    va, ma, oa, sa = parse(LOGS["A"])
    vb, mb, ob, sb = parse(LOGS["B"])
    for tag, o in (("A", oa), ("B", ob)):
        print(f"orphan[{tag}]={len(o)}")
        if o:
            for st, pg in o[:5]:
                print(f"  ORPHAN {st} {pg}")
    # zz 剔除（记账前）
    va = collections.Counter({k: v for k, v in va.items() if "/zz-" not in k[1]})
    vb = collections.Counter({k: v for k, v in vb.items() if "/zz-" not in k[1]})
    pa = sum(v for (s, _, _), v in va.items() if s == "Pass")
    pb = sum(v for (s, _, _), v in vb.items() if s == "Pass")
    fa = sum(v for (s, _, _), v in va.items() if s == "Fail")
    fb = sum(v for (s, _, _), v in vb.items() if s == "Fail")
    ta = sum(v for (s, _, _), v in va.items() if s == "Timeout")
    tb = sum(v for (s, _, _), v in vb.items() if s == "Timeout")
    print(f"raw A: P={pa} F={fa} T={ta}")
    print(f"raw B: P={pb} F={fb} T={tb}")
    print(f"DELTA: dP={pb-pa} dF={fb-fa} dT={tb-ta}")
    new_f = vb - va  # B 有 A 无（Fail/Timeout 面）
    gone_f = va - vb
    nf = sum(v for (s, _, _), v in new_f.items() if s in ("Fail", "Timeout"))
    gf = sum(v for (s, _, _), v in gone_f.items() if s in ("Fail", "Timeout"))
    print(f"NEW-F={nf}  F2P(gone-F)={gf}")
    p2f = sum(v for (s, _, _), v in new_f.items() if s == "Pass")
    print(f"NEW-PASS-in-B-only={sum(v for (s, _, _), v in new_f.items() if s == 'Pass')}  P2F={p2f}")
    # 明细
    def dump(label, items, n=40):
        if items:
            print(f"--- {label} (showing ≤{n})")
            for (s, pg, sub), v in sorted(items.items())[:n]:
                print(f"  {v}x {s} {pg} :: {sub[:90]}")
    dump("NEW in B (Fail/Timeout)", {k: v for k, v in new_f.items() if k[0] in ("Fail", "Timeout")})
    dump("GONE from A (Fail/Timeout)", {k: v for k, v in gone_f.items() if k[0] in ("Fail", "Timeout")})
    dump("NEW Pass in B", {k: v for k, v in new_f.items() if k[0] == "Pass"})
    dump("LOST Pass in B", {k: v for k, v in (va - vb).items() if k[0] == "Pass"})
    # Timeout 多重集恒等
    ta_set = collections.Counter({k: v for k, v in va.items() if k[0] == "Timeout"})
    tb_set = collections.Counter({k: v for k, v in vb.items() if k[0] == "Timeout"})
    print(f"Timeout-multiset-identical={ta_set == tb_set}")
    # 页集 comm（记账域）
    pages_a = {k[1] for k in va}
    pages_b = {k[1] for k in vb}
    print(f"pages A={len(pages_a)} B={len(pages_b)} onlyA={sorted(pages_a-pages_b)[:10]} onlyB={sorted(pages_b-pages_a)[:10]}")
    # 门
    gate = nf == 0 and p2f == 0 and len(oa) == 0 and len(ob) == 0
    print(f"GATE {'PASS' if gate else 'FAIL'} (NEW-F=0, P2F=0, orphan=0)")


if __name__ == "__main__":
    main()
