#!/usr/bin/env python3
"""严格逐子测交集对照（FR-6）：需要同 SHA 的逐子测名原始结果。"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent.parent.parent
STRICT_SCHEMA = "zeroweb-wpt-strict-subtests/v1"
NEUTRAL = {"Unsupported", "NotRun", "PreconditionFailed", "Skip", "Skipped"}
DEFAULT_ENV_MARKERS = ["zw-static-corpus"]


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def _normalize_url(url: str) -> str:
    return url if url.startswith("/") else "/" + url


def load_zw_subtests(directory: Path) -> tuple[dict[str, dict[str, dict]], list[str]]:
    try:
        from wptfyi_integrity import load_raw_results, normalize_url, runner_result_files
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_integrity import load_raw_results, normalize_url, runner_result_files
    directory = Path(directory)
    if not directory.is_dir():
        raise ToolError(f"ZW 结果目录不存在: {directory}")
    files = runner_result_files(directory)
    if not files:
        raise ToolError(f"ZW 结果目录无 JSON: {directory}")
    merged: dict[str, dict[str, dict]] = {}
    conflicts: list[str] = []
    for path in files:
        for record in load_raw_results(path):
            url = normalize_url(record["url"])
            bucket = merged.setdefault(url, {})
            for sub in record.get("subtests", []):
                name = sub["name"] if sub["name"] is not None else "*"
                entry = {"status": sub["status"], "message": sub.get("message") or ""}
                if name in bucket:
                    if bucket[name]["status"] != entry["status"] or bucket[name]["message"] != entry["message"]:
                        conflicts.append(f"{url}::{name}")
                bucket[name] = entry
    return merged, sorted(set(conflicts))


def load_browser_raw(path: Path) -> dict[str, dict[str, dict[str, str]]]:
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ToolError(f"读取浏览器逐子测原始结果失败 {path}: {error}") from error
    if not isinstance(data, dict) or not data:
        raise ToolError("browser raw 须为非空对象 {product: {url: {subtest: status}}}")
    result: dict[str, dict[str, dict[str, str]]] = {}
    for product, urls in data.items():
        if not isinstance(urls, dict):
            raise ToolError(f"{product} 原始结果须为对象")
        result[product] = {}
        for url, subtests in urls.items():
            if not isinstance(url, str) or not isinstance(subtests, dict):
                raise ToolError(f"{product} {url!r} 形状非法")
            clean = {}
            for name, status in subtests.items():
                if not isinstance(name, str) or not isinstance(status, str):
                    raise ToolError(f"{product} {url} 子测条目非法")
                clean[name] = status
            result[product][_normalize_url(url)] = clean
    return result


def _normalize_raw_status(status) -> str:
    value = str(status or "").strip().upper()
    return "Pass" if value in {"PASS", "OK", "P", "O"} else "Fail"


def load_wptfyi_report(path: Path, product: str) -> dict[str, dict[str, dict[str, str]]]:
    """读取 wpt.fyi 原始 report.json，转换为 {product: {url: {subtest: Pass/Fail}}}。"""
    raw = Path(path).read_bytes()
    if raw[:2] == b"\x1f\x8b":
        import gzip
        raw = gzip.decompress(raw)
    try:
        data = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ToolError(f"读取 wpt.fyi 原始报告失败 {path}: {error}") from error
    entries = []
    if isinstance(data, dict) and isinstance(data.get("results"), list):
        entries = data["results"]
    elif isinstance(data, dict) and isinstance(data.get("results"), dict):
        entries = [dict(value, test=key) for key, value in data["results"].items()
                   if isinstance(value, dict)]
    elif isinstance(data, dict) and isinstance(data.get("tests"), dict):
        entries = [dict(value, test=key) for key, value in data["tests"].items()]
    elif isinstance(data, list):
        entries = data
    elif isinstance(data, dict):
        entries = [dict(value, test=key) for key, value in data.items() if isinstance(value, dict)]
    else:
        raise ToolError(f"wpt.fyi 原始报告形状非法: {path}")
    result: dict[str, dict[str, str]] = {}
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        url = entry.get("test") or entry.get("path") or entry.get("url")
        if not isinstance(url, str):
            continue
        url = _normalize_url(url)
        bucket = result.setdefault(url, {})
        subtests = entry.get("subtests")
        if isinstance(subtests, dict):
            items = subtests.items()
        elif isinstance(subtests, list):
            items = [(sub.get("name"), sub.get("status")) for sub in subtests if isinstance(sub, dict)]
        else:
            items = []
        for name, status in items:
            if isinstance(name, str):
                bucket[name] = _normalize_raw_status(status)
    if not result:
        raise ToolError(f"wpt.fyi 原始报告无逐子测结果: {path}")
    return {product: result}


def strict_subtest_metrics(zw_results: dict[str, dict[str, dict]],
                           browser_raw: dict[str, dict[str, dict[str, str]]],
                           env_markers: list[str] | None = None) -> dict:
    if not browser_raw:
        raise ToolError("缺少浏览器逐子测原始结果，不能计算严格交集")
    markers = list(env_markers or DEFAULT_ENV_MARKERS)
    products = sorted(browser_raw)
    counts = {
        "three_browser_pass": 0, "chrome_pass": 0, "true_common_pass": 0,
        "zw_failed": 0, "zw_not_run": 0, "zw_env_blocked": 0,
        "enumeration_zw_extra": 0, "enumeration_zw_missing": 0,
        "files_compared": 0, "files_union": 0,
    }
    details = []
    all_urls = set(zw_results) | {u for p in products for u in browser_raw[p]}
    counts["files_union"] = len(all_urls)
    for url in sorted(all_urls):
        zw_subs = zw_results.get(url, {})
        per_product = {p: browser_raw[p].get(url, {}) for p in products}
        three_pass = set()
        if all(per_product.values()):
            common = set(per_product[products[0]])
            for p in products[1:]:
                common &= set(per_product[p])
            three_pass = {n for n in common if all(per_product[p][n] == "Pass" for p in products)}
        chrome = "chrome" if "chrome" in per_product else products[0]
        chrome_pass = {n for n, st in per_product[chrome].items() if st == "Pass"}
        names_expected = set(three_pass)
        for subs in per_product.values():
            names_expected |= set(subs)
        zw_names = set(zw_subs)
        item = {
            "url": url,
            "three_browser_pass": len(three_pass),
            "chrome_pass": len(chrome_pass),
            "true_common_pass": 0,
            "zw_failed": [],
            "zw_not_run": [],
            "zw_env_blocked": [],
            "enumeration_zw_extra": sorted(zw_names - names_expected),
            "enumeration_zw_missing": sorted((names_expected & chrome_pass) - zw_names),
        }
        counts["three_browser_pass"] += len(three_pass)
        counts["chrome_pass"] += len(chrome_pass)
        counts["enumeration_zw_extra"] += len(item["enumeration_zw_extra"])
        counts["enumeration_zw_missing"] += len(item["enumeration_zw_missing"])
        for name in sorted(three_pass):
            entry = zw_subs.get(name)
            if entry is None or entry["status"] in NEUTRAL:
                counts["zw_not_run"] += 1
                item["zw_not_run"].append(name)
            elif entry["status"] == "Pass":
                counts["true_common_pass"] += 1
                item["true_common_pass"] += 1
            else:
                if any(marker in entry.get("message", "") for marker in markers):
                    counts["zw_env_blocked"] += 1
                    item["zw_env_blocked"].append(name)
                else:
                    counts["zw_failed"] += 1
                    item["zw_failed"].append(name)
        if three_pass or chrome_pass or zw_names:
            counts["files_compared"] += 1
        details.append(item)
    return {
        "schema": STRICT_SCHEMA,
        "available": True,
        "source": "raw_subtest_names",
        "products": products,
        "counts": counts,
        "details": details,
    }


def cmd_strict(args) -> None:
    zw, conflicts = load_zw_subtests(Path(args.zw_results))
    raw = load_browser_raw(Path(args.browser_raw)) if args.browser_raw else {}
    for spec in args.wptfyi_raw:
        product, sep, report = spec.partition("=")
        if not sep or not product.strip() or not report.strip():
            raise ToolError("--wptfyi-raw 需为 product=report.json")
        raw.update(load_wptfyi_report(Path(report), product.strip()))
    if not raw:
        raise ToolError("缺少 --browser-raw 或 --wptfyi-raw")
    report = strict_subtest_metrics(zw, raw, args.env_marker or DEFAULT_ENV_MARKERS)
    report["zw_conflicts"] = conflicts
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"严格子测对照: {args.out} counts={report['counts']}")


def run_self_test() -> None:
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        results = root / "zw"
        results.mkdir()
        (results / "a.json").write_text(json.dumps([
            ["x/a.html", [
                {"name": "s1", "status": "Pass", "message": None},
                {"name": "s2", "status": "Fail", "message": "assert"},
                {"name": "s3", "status": "Fail", "message": "zw-static-corpus: no server"},
                {"name": "s4", "status": "NotRun", "message": None},
                {"name": "zw-extra", "status": "Pass", "message": None},
            ]],
            ["x/b.html", [{"name": "b1", "status": "Pass", "message": None}]],
        ]))
        zw, conflicts = load_zw_subtests(results)
        assert not conflicts
        raw = {
            "chrome": {
                "/x/a.html": {"s1": "Pass", "s2": "Pass", "s3": "Pass", "s4": "Pass"},
                "/x/b.html": {"b1": "Pass", "b2": "Pass"},
            },
            "firefox": {
                "/x/a.html": {"s1": "Pass", "s2": "Pass", "s3": "Pass", "s4": "Pass"},
                "/x/b.html": {"b1": "Pass"},
            },
            "safari": {
                "/x/a.html": {"s1": "Pass", "s2": "Pass", "s3": "Pass", "s4": "Pass"},
                "/x/b.html": {"b1": "Pass"},
            },
        }
        m = strict_subtest_metrics(zw, raw)
        c = m["counts"]
        assert c["three_browser_pass"] == 5
        assert c["chrome_pass"] == 6
        assert c["true_common_pass"] == 2  # s1 + b1
        assert c["zw_failed"] == 1
        assert c["zw_env_blocked"] == 1
        assert c["zw_not_run"] == 1
        assert c["enumeration_zw_extra"] == 1  # zw-extra
        assert c["enumeration_zw_missing"] == 1  # b2 chrome pass missing in ZW
        # wpt.fyi 原始 report.json 形状适配
        raw_path = root / "chrome-report.json"
        raw_path.write_text(json.dumps({"results": [
            {"test": "/x/a.html", "subtests": [
                {"name": "s1", "status": "PASS"}, {"name": "s2", "status": "FAIL"},
                {"name": "s3", "status": "PASS"}, {"name": "s4", "status": "TIMEOUT"},
            ]},
            {"test": "/x/b.html", "subtests": [
                {"name": "b1", "status": "PASS"}, {"name": "b2", "status": "PASS"},
            ]},
        ]}))
        raw_from_report = load_wptfyi_report(raw_path, "chrome")
        assert raw_from_report["chrome"]["/x/a.html"]["s1"] == "Pass"
        assert raw_from_report["chrome"]["/x/a.html"]["s2"] == "Fail"
        # summary-only 缺原始结果时不得伪造严格交集
        try:
            strict_subtest_metrics(zw, {})
            raise AssertionError("缺浏览器原始结果未被拒绝")
        except ToolError:
            pass
    print("wptfyi_strict self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("strict")
    p.add_argument("--zw-results", required=True)
    p.add_argument("--browser-raw")
    p.add_argument("--wptfyi-raw", action="append", default=[],
                   help="product=report.json，可重复；与 --browser-raw 二选一或合并")
    p.add_argument("--env-marker", action="append")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_strict)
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
