#!/usr/bin/env python3
"""FR-8 配对多轮波动核验：至少三轮 old/new 结果按 case/subtest 判定可信变化。"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
SCHEMA = "zeroweb-wpt-paired-rounds/v1"
CATEGORIES = (
    "confirmed_improvement", "confirmed_regression", "confirmed_status_change",
    "flaky_old_arm", "flaky_new_arm", "missing_round", "arm_only",
)


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def load_round(directory: Path) -> dict[str, dict[str, str]]:
    try:
        from wptfyi_bridge import load_result_dir
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_bridge import load_result_dir
    return load_result_dir(Path(directory))


def analyze_paired_rounds(old_rounds: list[dict[str, dict[str, str]]],
                          new_rounds: list[dict[str, dict[str, str]]],
                          min_rounds: int = 3) -> dict:
    if len(old_rounds) < min_rounds or len(new_rounds) < min_rounds:
        raise ToolError(f"配对核验至少需要 {min_rounds} 轮 old/new 结果")
    all_urls = set()
    for result in old_rounds + new_rounds:
        all_urls |= set(result)
    details: dict[str, list[dict]] = {cat: [] for cat in CATEGORIES}
    unchanged = 0
    for url in sorted(all_urls):
        names: set[str] = set()
        for result in old_rounds + new_rounds:
            names |= set(result.get(url, {}))
        if not names:
            names = {"*"}
        for name in sorted(names):
            old_values = [r.get(url, {}).get(name) for r in old_rounds]
            new_values = [r.get(url, {}).get(name) for r in new_rounds]
            if all(v is None for v in old_values + new_values):
                continue
            if all(v is None for v in old_values) or all(v is None for v in new_values):
                details["arm_only"].append(
                    {"url": url, "subtest": name, "old": old_values, "new": new_values})
                continue
            if any(v is None for v in old_values + new_values):
                details["missing_round"].append(
                    {"url": url, "subtest": name, "old": old_values, "new": new_values})
                continue
            if len(set(old_values)) > 1:
                details["flaky_old_arm"].append(
                    {"url": url, "subtest": name, "old": old_values, "new": new_values})
                continue
            if len(set(new_values)) > 1:
                details["flaky_new_arm"].append(
                    {"url": url, "subtest": name, "old": old_values, "new": new_values})
                continue
            old_s, new_s = old_values[0], new_values[0]
            if old_s == new_s:
                unchanged += 1
                continue
            record = {"url": url, "subtest": name, "old": old_s, "new": new_s}
            if old_s == "Pass" and new_s != "Pass":
                details["confirmed_regression"].append(record)
            elif old_s != "Pass" and new_s == "Pass":
                details["confirmed_improvement"].append(record)
            else:
                details["confirmed_status_change"].append(record)
    counts = {cat: len(items) for cat, items in details.items()}
    counts["unchanged"] = unchanged
    return {
        "schema": SCHEMA,
        "old_rounds": len(old_rounds),
        "new_rounds": len(new_rounds),
        "min_rounds": min_rounds,
        "noise_free": all(counts[c] == 0 for c in (
            "flaky_old_arm", "flaky_new_arm", "missing_round")),
        "counts": counts,
        "details": details,
    }


def cmd_paired(args) -> None:
    old_dirs = [Path(p) for p in args.old_rounds.split(",") if p.strip()]
    new_dirs = [Path(p) for p in args.new_rounds.split(",") if p.strip()]
    report = analyze_paired_rounds([load_round(p) for p in old_dirs],
                                   [load_round(p) for p in new_dirs], args.min_rounds)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"配对多轮核验: {args.out} noise_free={report['noise_free']} counts={report['counts']}")


def run_self_test() -> None:
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        def write_round(name: str, statuses: dict) -> dict:
            d = root / name
            d.mkdir()
            for i, (url, sub) in enumerate(statuses.items()):
                (d / f"{i}.json").write_text(json.dumps({
                    "kind": "reftest",
                    "results": [{"id": url, "passed": sub == "Pass"}],
                }))
            return load_round(d)
        old = [write_round(f"o{i}", {"/a.html": "Pass", "/b.html": "Fail", "/c.html": "Pass"})
               for i in range(3)]
        new = [write_round(f"n{i}", {"/a.html": "Pass", "/b.html": "Pass", "/c.html": "Fail"})
               for i in range(3)]
        report = analyze_paired_rounds(old, new)
        assert report["noise_free"] and report["counts"]["confirmed_improvement"] == 1
        assert report["counts"]["confirmed_regression"] == 1
        assert report["counts"]["unchanged"] == 1
        new[1]["/a.html"]["*"] = "Fail"
        report = analyze_paired_rounds(old, new)
        assert not report["noise_free"] and report["counts"]["flaky_new_arm"] == 1
        try:
            analyze_paired_rounds(old[:2], new)
            raise AssertionError("少于三轮未被拒绝")
        except ToolError:
            pass
    print("wptfyi_paired self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("paired")
    p.add_argument("--old-rounds", required=True, help="逗号分隔结果目录，至少 3 轮")
    p.add_argument("--new-rounds", required=True, help="逗号分隔结果目录，至少 3 轮")
    p.add_argument("--min-rounds", type=int, default=3)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_paired)
    p = sub.add_parser("self-test")
    p.set_defaults(func=lambda _a: run_self_test())
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    try:
        main()
    except ToolError as error:
        print(f"错误: {error.message}", file=sys.stderr)
        raise SystemExit(1) from None
