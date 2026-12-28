#!/usr/bin/env python3
"""WPT 双基线桥接（M3）：旧/新 pin 语料差额与逐 case 状态分类。"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
BRIDGE_SCHEMA = "zeroweb-wpt-bridge/v1"


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def _load_json(path: Path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取 {path} 失败: {error}") from error


def _case_key(case: dict) -> tuple[str, str]:
    return (case["type"], case["url"])


def compare_corpus_locks(old_lock: dict, new_lock: dict) -> dict:
    old_cases = {_case_key(c): c for c in old_lock.get("cases", [])}
    new_cases = {_case_key(c): c for c in new_lock.get("cases", [])}
    old_files = old_lock.get("files", {})
    new_files = new_lock.get("files", {})
    resource_changed = sorted(
        path for path in set(old_files) & set(new_files)
        if old_files[path].get("sha256") != new_files[path].get("sha256")
    )
    raw_added = set(new_cases) - set(old_cases)
    raw_removed = set(old_cases) - set(new_cases)
    renamed_verified, renamed_unverified = [], []
    used_removed, used_added = set(), set()
    for old_key in sorted(raw_removed - used_removed):
        old = old_cases[old_key]
        old_rel = old["url"].split("?", 1)[0].lstrip("/")
        old_digest = old_files.get(old_rel, {}).get("sha256")
        for new_key in sorted(raw_added - used_added):
            new = new_cases[new_key]
            if old["type"] != new["type"]:
                continue
            new_rel = new["url"].split("?", 1)[0].lstrip("/")
            new_digest = new_files.get(new_rel, {}).get("sha256")
            if old.get("source") and old.get("source") == new.get("source") and old_digest == new_digest:
                renamed_verified.append({
                    "old": old["url"], "new": new["url"], "type": old["type"],
                    "source": old.get("source"),
                })
                used_removed.add(old_key); used_added.add(new_key)
                break
            if old_rel.rsplit("/", 1)[-1] == new_rel.rsplit("/", 1)[-1] and old["type"] == new["type"]:
                renamed_unverified.append({"old": old["url"], "new": new["url"], "type": old["type"]})
                used_removed.add(old_key); used_added.add(new_key)
                break
    added = [new_cases[k] for k in sorted(raw_added - used_added)]
    removed = [old_cases[k] for k in sorted(raw_removed - used_removed)]
    metadata_changed = []
    for key in sorted(set(old_cases) & set(new_cases)):
        old, new = old_cases[key], new_cases[key]
        changed = [f for f in ("source", "references", "fuzzy", "timeout", "testdriver")
                   if old.get(f) != new.get(f)]
        if changed:
            metadata_changed.append({"url": key[1], "type": key[0], "fields": changed})
    return {
        "same_revision": old_lock.get("revision") == new_lock.get("revision"),
        "old_revision": old_lock.get("revision"),
        "new_revision": new_lock.get("revision"),
        "added": added,
        "removed": removed,
        "renamed_verified": renamed_verified,
        "renamed_unverified": renamed_unverified,
        "metadata_changed": metadata_changed,
        "resource_changed": resource_changed,
        "files_added": sorted(set(new_files) - set(old_files)),
        "files_removed": sorted(set(old_files) - set(new_files)),
    }


def load_result_dir(directory: Path) -> dict[str, dict[str, str]]:
    """读取 runner --json 结果目录：{url: {subtest_name_or_*: status}}。"""
    try:
        from wptfyi_integrity import load_raw_results, normalize_url, runner_result_files
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_integrity import load_raw_results, normalize_url, runner_result_files
    directory = Path(directory)
    if not directory.is_dir():
        raise ToolError(f"结果目录不存在: {directory}")
    files = runner_result_files(directory)
    if not files:
        raise ToolError(f"结果目录无 JSON: {directory}")
    merged: dict[str, dict[str, str]] = {}
    conflicts = []
    for path in files:
        records = load_raw_results(path)
        for record in records:
            url = normalize_url(record["url"])
            bucket = merged.setdefault(url, {})
            for sub in record.get("subtests", []):
                name = sub["name"] if sub["name"] is not None else "*"
                status = sub["status"]
                if name in bucket and bucket[name] != status:
                    conflicts.append(f"{url}::{name} {bucket[name]} vs {status}")
                    bucket[name] = "<conflict>"
                else:
                    bucket[name] = status
    return merged


def classify_subtest_changes(old_results: dict | None, new_results: dict | None,
                             corpus_diff: dict | None = None, pair: str = "pin") -> dict:
    old_results = old_results or {}
    new_results = new_results or {}
    resource_changed = set((corpus_diff or {}).get("resource_changed", []))
    added_manifest = {c["url"] for c in (corpus_diff or {}).get("added", [])}
    removed_manifest = {c["url"] for c in (corpus_diff or {}).get("removed", [])}
    old_renames = {
        item["old"]: item["new"]
        for item in (corpus_diff or {}).get("renamed_unverified", [])
    }
    new_renames = {v: k for k, v in old_renames.items()}
    categories: dict[str, list[dict]] = {}

    def add(cat: str, url: str, subtest: str | None, old: str | None, new: str | None) -> None:
        categories.setdefault(cat, []).append(
            {"url": url, "subtest": subtest, "old": old, "new": new}
        )

    for url in sorted(set(old_results) | set(new_results)):
        old_subs = old_results.get(url)
        new_subs = new_results.get(url)
        stripped = url.split("?", 1)[0].lstrip("/")
        if old_subs is None and new_subs is not None:
            if url in new_renames:
                continue  # 配对改名在旧路径一侧统一记账，不自动迁移
            add("manifest_added" if url in added_manifest else "coverage_restored", url, None, None, "present")
            continue
        if old_subs is not None and new_subs is None:
            if url in old_renames:
                add("renamed_unverified", url, None, "present", f"candidate={old_renames[url]}")
                continue
            add("manifest_removed" if url in removed_manifest else "result_lost", url, None, "present", None)
            continue
        old_subs = old_subs or {}
        new_subs = new_subs or {}
        resource_change = pair == "pin" and stripped in resource_changed
        for name in sorted(set(old_subs) - set(new_subs)):
            add("enumeration_change", url, name, old_subs[name], None)
        for name in sorted(set(new_subs) - set(old_subs)):
            add("enumeration_change", url, name, None, new_subs[name])
        for name in sorted(set(old_subs) & set(new_subs)):
            old, new = old_subs[name], new_subs[name]
            if old == new:
                continue
            if "<conflict>" in (old, new):
                add("conflict_pending_rerun", url, name, old, new)
                continue
            if resource_change:
                add("upstream_resource_change", url, name, old, new)
                continue
            if old == "Pass" and new != "Pass":
                add("pass_regression", url, name, old, new)
                continue
            if new == "Pass":
                if old == "Timeout":
                    cat = "timeout_recovered"
                elif old == "NotRun":
                    cat = "notrun_recovered"
                elif old == "Fail":
                    cat = "fail_to_pass"
                else:
                    cat = "semantic_change"
                add(cat, url, name, old, new)
                continue
            add("status_changed", url, name, old, new)
    return {
        "pair": pair,
        "total_changes": sum(len(v) for v in categories.values()),
        "categories": {k: len(v) for k, v in sorted(categories.items())},
        "details": dict(sorted(categories.items())),
    }


def build_bridge(old_lock: dict, new_lock: dict, old_pin_old_engine=None,
                 new_pin_old_engine=None, new_pin_new_engine=None,
                 decision: dict | None = None) -> dict:
    corpus = compare_corpus_locks(old_lock, new_lock)
    pin_delta = None
    engine_delta = None
    if old_pin_old_engine is not None and new_pin_old_engine is not None:
        pin_delta = classify_subtest_changes(
            old_pin_old_engine, new_pin_old_engine, corpus, pair="pin")
    if new_pin_old_engine is not None and new_pin_new_engine is not None:
        engine_delta = classify_subtest_changes(
            new_pin_old_engine, new_pin_new_engine, corpus, pair="engine")
    approve = bool(decision and decision.get("approve_switch"))
    note = (decision or {}).get("note", "").strip() if decision else ""
    switch_eligible = bool(
        approve and note and pin_delta is not None and engine_delta is not None
        and not any("conflict_pending_rerun" in d["categories"] for d in (pin_delta, engine_delta))
    )
    return {
        "schema": BRIDGE_SCHEMA,
        "old_acceptance_preserved": True,
        "default_pin": "new" if switch_eligible else "old",
        "switch_eligible": switch_eligible,
        "decision": {"approve_switch": approve, "note": note},
        "corpus_diff": corpus,
        "pin_delta": pin_delta,
        "engine_delta": engine_delta,
        "unverified_renames": len(corpus["renamed_unverified"]),
    }


def render_bridge_markdown(report: dict) -> str:
    lines = ["# WPT 双基线桥接报告", "",
             f"- 默认 pin：`{report['default_pin']}`；旧验收线保留："
             f"`{report['old_acceptance_preserved']}`；可切换：`{report['switch_eligible']}`"]
    corpus = report["corpus_diff"]
    lines += [
        f"- 旧 revision：`{corpus['old_revision']}`；新 revision：`{corpus['new_revision']}`",
        f"- 语料：新增 {len(corpus['added'])}，删除 {len(corpus['removed'])}，"
        f"已验证改名 {len(corpus['renamed_verified'])}，未验证改名 {len(corpus['renamed_unverified'])}，"
        f"元数据变更 {len(corpus['metadata_changed'])}，资源变化 {len(corpus['resource_changed'])}",
    ]
    for key in ("pin_delta", "engine_delta"):
        delta = report.get(key)
        if delta:
            lines.append(f"- {key} 变化 {delta['total_changes']}："
                         + (", ".join(f"{k}={v}" for k, v in delta["categories"].items()) or "无"))
        else:
            lines.append(f"- {key}：未提供完整配对结果，未计算")
    if corpus["renamed_unverified"]:
        lines.append("- 未证明等价的改名不自动迁移：" + ", ".join(
            f"{x['old']}→{x['new']}" for x in corpus["renamed_unverified"][:10]))
    lines.append("- 新阈值切换需各专项确认并记录 decision note；未记录前默认保持旧 pin。")
    return "\n".join(lines) + "\n"


def cmd_bridge(args) -> None:
    old_lock = _load_json(args.old_lock)
    new_lock = _load_json(args.new_lock)
    stages = {}
    for name in ("old_pin_old_engine", "new_pin_old_engine", "new_pin_new_engine"):
        value = getattr(args, name)
        stages[name] = load_result_dir(Path(value)) if value else None
    decision = _load_json(args.decision) if args.decision else None
    report = build_bridge(old_lock, new_lock, decision=decision, **stages)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    out.with_suffix(".md").write_text(render_bridge_markdown(report), encoding="utf-8")
    print(f"桥接报告: {out}（默认 pin={report['default_pin']}）")


def run_self_test() -> None:
    import tempfile
    old_lock = {
        "revision": "a" * 40,
        "files": {
            "x/a.html": {"sha256": "1" * 64, "bytes": 1},
            "x/timeout.html": {"sha256": "2" * 64, "bytes": 1},
            "x/r.html": {"sha256": "3" * 64, "bytes": 1},
            "x/enum.html": {"sha256": "4" * 64, "bytes": 1},
            "x/eng.html": {"sha256": "5" * 64, "bytes": 1},
            "x/nr.html": {"sha256": "c" * 64, "bytes": 1},
            "x/old.html": {"sha256": "6" * 64, "bytes": 1},
            "x/u.html": {"sha256": "7" * 64, "bytes": 1},
            "x/gone.html": {"sha256": "8" * 64, "bytes": 1},
        },
        "cases": [
            {"url": "/x/a.html", "type": "testharness", "references": []},
            {"url": "/x/timeout.html", "type": "testharness", "references": []},
            {"url": "/x/r.html", "type": "testharness", "references": []},
            {"url": "/x/enum.html", "type": "testharness", "references": []},
            {"url": "/x/eng.html", "type": "testharness", "references": []},
            {"url": "/x/nr.html", "type": "testharness", "references": []},
            {"url": "/x/old.html", "type": "testharness", "source": "/s/rename.js", "references": []},
            {"url": "/x/u.html", "type": "testharness", "source": "/old/u.js", "references": []},
            {"url": "/x/gone.html", "type": "testharness", "references": []},
        ],
    }
    new_lock = {
        "revision": "b" * 40,
        "files": {
            "x/a.html": {"sha256": "1" * 64, "bytes": 1},
            "x/timeout.html": {"sha256": "2" * 64, "bytes": 1},
            "x/r.html": {"sha256": "9" * 64, "bytes": 2},
            "x/enum.html": {"sha256": "4" * 64, "bytes": 1},
            "x/eng.html": {"sha256": "5" * 64, "bytes": 1},
            "x/nr.html": {"sha256": "c" * 64, "bytes": 1},
            "x/nr.html": {"sha256": "c" * 64, "bytes": 1},
            "x/new.html": {"sha256": "6" * 64, "bytes": 1},
            "y/u.html": {"sha256": "a" * 64, "bytes": 2},
            "x/add.html": {"sha256": "b" * 64, "bytes": 1},
        },
        "cases": [
            {"url": "/x/a.html", "type": "testharness", "references": [["/x/ref.css", "=="]]},
            {"url": "/x/timeout.html", "type": "testharness", "references": []},
            {"url": "/x/r.html", "type": "testharness", "references": []},
            {"url": "/x/enum.html", "type": "testharness", "references": []},
            {"url": "/x/eng.html", "type": "testharness", "references": []},
            {"url": "/x/nr.html", "type": "testharness", "references": []},
            {"url": "/x/nr.html", "type": "testharness", "references": []},
            {"url": "/x/new.html", "type": "testharness", "source": "/s/rename.js", "references": []},
            {"url": "/y/u.html", "type": "testharness", "source": "/new/u.js", "references": []},
            {"url": "/x/add.html", "type": "testharness", "references": []},
        ],
    }
    corpus = compare_corpus_locks(old_lock, new_lock)
    assert [c["url"] for c in corpus["added"]] == ["/x/add.html"]
    assert [c["url"] for c in corpus["removed"]] == ["/x/gone.html"]
    assert corpus["renamed_verified"][0]["old"] == "/x/old.html"
    assert corpus["renamed_unverified"][0]["old"] == "/x/u.html"
    assert "x/r.html" in corpus["resource_changed"]
    assert any(m["url"] == "/x/a.html" for m in corpus["metadata_changed"])

    def write_results(directory: Path, data: dict) -> dict:
        directory.mkdir(parents=True)
        for index, (url, subtests) in enumerate(saved := data.items()):
            (directory / f"{index}.json").write_text(json.dumps([
                [url.lstrip("/"), [{"name": n, "status": s, "message": None}
                                   for n, s in subtests.items()]]
            ]), encoding="utf-8")
        return saved

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        old_pin_old = {
            "/x/a.html": {"s": "Pass"}, "/x/timeout.html": {"s": "Timeout"},
            "/x/r.html": {"s": "Fail"}, "/x/enum.html": {"a": "Pass"},
            "/x/eng.html": {"s": "Fail"}, "/x/nr.html": {"s": "Fail"},
            "/x/u.html": {"s": "Pass"},
        }
        new_pin_old = {
            "/x/a.html": {"s": "Pass"}, "/x/timeout.html": {"s": "Pass"},
            "/x/r.html": {"s": "Pass"}, "/x/enum.html": {"a": "Pass", "b": "Pass"},
            "/x/eng.html": {"s": "Fail"}, "/x/nr.html": {"s": "Pass"},
            "/x/newcov.html": {"s": "Pass"},
        }
        new_pin_new = {
            "/x/a.html": {"s": "Timeout"}, "/x/timeout.html": {"s": "Pass"},
            "/x/r.html": {"s": "Pass"}, "/x/enum.html": {"a": "Pass", "b": "Pass"},
            "/x/eng.html": {"s": "Pass"}, "/x/newcov.html": {"s": "Pass"},
        }
        dirs = []
        for name, data in (("old_pin_old", old_pin_old),
                           ("new_pin_old", new_pin_old),
                           ("new_pin_new", new_pin_new)):
            directory = root / name
            directory.mkdir()
            for index, (url, subs) in enumerate(data.items()):
                (directory / f"{index}.json").write_text(json.dumps([
                    [url if url.startswith("/") else "/" + url,
                     [{"name": n, "status": s, "message": None} for n, s in subs.items()]]
                ]), encoding="utf-8")
            dirs.append(load_result_dir(directory))
        assert dirs[0]["/x/timeout.html"]["s"] == "Timeout"
        report = build_bridge(old_lock, new_lock, *dirs)
        cats = report["pin_delta"]["categories"]
        assert cats.get("timeout_recovered", 0) == 1, cats
        assert cats.get("coverage_restored", 0) == 1, cats
        assert cats.get("enumeration_change", 0) == 1, cats
        assert cats.get("fail_to_pass", 0) >= 1, cats
        assert cats.get("upstream_resource_change", 0) == 1, cats
        assert report["engine_delta"]["categories"].get("fail_to_pass", 0) == 1
        assert report["engine_delta"]["categories"].get("pass_regression", 0) == 1
        assert report["default_pin"] == "old" and report["old_acceptance_preserved"]
        approved = build_bridge(old_lock, new_lock, *dirs,
                                decision={"approve_switch": True, "note": "专项确认"})
        assert approved["switch_eligible"] and approved["default_pin"] == "new"
        assert "未验证改名" in render_bridge_markdown(report)
        # 未验证改名不会被当作等价迁移
        assert report["unverified_renames"] == 1
    print("wptfyi_bridge self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("bridge")
    p.add_argument("--old-lock", required=True)
    p.add_argument("--new-lock", required=True)
    p.add_argument("--old-pin-old-engine")
    p.add_argument("--new-pin-old-engine")
    p.add_argument("--new-pin-new-engine")
    p.add_argument("--decision")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_bridge)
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
