#!/usr/bin/env python3
"""WPT reftest 完整性（R0/R1）：语料 case 枚举、六片计划与结果账本审计。"""
from __future__ import annotations

import argparse
import hashlib
import html as html_mod
import json
import re
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent.parent.parent
PLAN_SCHEMA = "zeroweb-wpt-reftest-plan/v1"
AUDIT_SCHEMA = "zeroweb-wpt-reftest-audit/v1"
RENDER_UNLOCK_PREFIXES = {
    "css/css-svg/", "css/css-masking/", "css/css-shapes/",
    "css/css-transforms/svg/", "svg/", "html/canvas/", "canvas/",
}
CANVAS_UNLOCK_PREFIXES = {"canvas/", "html/canvas/", "offscreencanvas/"}


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def _sha256(payload: bytes) -> str:
    return hashlib.sha256(payload).hexdigest()


def _fnv1a64(text: str) -> int:
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def load_skip_list(path: Path) -> list[str]:
    try:
        lines = Path(path).read_text(encoding="utf-8").splitlines()
    except OSError:
        return []
    return [line.strip() for line in lines if line.strip() and not line.strip().startswith("#")]


def should_skip(rel: str, skip_list: list[str], include_canvas=False,
                include_render_domains=False) -> bool:
    lower = rel.lower()
    for pattern in skip_list:
        pat = pattern.lower()
        if include_canvas and pat in CANVAS_UNLOCK_PREFIXES:
            continue
        if include_render_domains and pat in RENDER_UNLOCK_PREFIXES:
            continue
        if pat in lower:
            return True
    return False


def _rust_contains_attr(tag_lower: str, attr: str, value: str) -> bool:
    for pattern in (f'{attr}="{value}"', f"{attr}='{value}'", f"{attr}={value}"):
        if pattern in tag_lower:
            return True
    idx = tag_lower.find(attr)
    if idx < 0:
        return False
    after = tag_lower[idx + len(attr):].lstrip()
    if not after.startswith("="):
        return False
    after = after[1:].lstrip()
    if after[:1] in ("'", '"'):
        quote = after[0]
        end = after[1:].find(quote)
        if end >= 0 and value in after[1:1 + end].split():
            return True
    return False


def _rust_extract_attr(tag: str, attr: str) -> str | None:
    idx = tag.find(f"{attr}=")
    if idx < 0:
        return None
    after = tag[idx + len(attr) + 1:].lstrip()
    if after[:1] in ('"', "'"):
        quote = after[0]
        end = after[1:].find(quote)
        return after[1:1 + end] if end >= 0 else None
    end = next((i for i, c in enumerate(after) if c.isspace() or c == ">"), len(after))
    return after[:end]


def extract_reftest_links(html_text: str) -> list[dict]:
    """逐字镜像 runner 的注释跳过与 link 解析：`--!>` 不算注释结束。"""
    refs = []
    pos = 0
    while pos < len(html_text):
        comment_start = html_text.find("<!--", pos)
        link_start = html_text.find("<link", pos)
        if comment_start >= 0 and (link_start < 0 or comment_start < link_start):
            comment_end = html_text.find("-->", comment_start)
            if comment_end < 0:
                break
            pos = comment_end + 3
            continue
        if link_start < 0:
            break
        tag_end = html_text.find(">", link_start)
        if tag_end < 0:
            break
        tag = html_text[link_start:tag_end]
        tag_lower = tag.lower()
        is_match = _rust_contains_attr(tag_lower, "rel", "match")
        is_mismatch = _rust_contains_attr(tag_lower, "rel", "mismatch")
        if is_match or is_mismatch:
            href = _rust_extract_attr(tag, "href")
            if href is not None:
                refs.append({"href": href, "relation": "==" if is_match else "!="})
        pos = tag_end + 1
    return refs

def _attr(tag: str, name: str) -> str | None:
    match = re.search(
        rf'\b{name}\s*=\s*(?:"([^"]*)"|\'([^\']*)\'|([^\s>]+))', tag, flags=re.I
    )
    if not match:
        return None
    return html_mod.unescape(next(g for g in match.groups() if g is not None))


def parse_fuzzy_meta(html_text: str):
    lower = html_text.lower()
    pos = lower.find('name="fuzzy"')
    if pos < 0:
        pos = lower.find("name=fuzzy")
    if pos < 0:
        return None
    start = lower.rfind("<meta", 0, pos)
    end = lower.find(">", start) if start >= 0 else -1
    if start < 0 or end < 0:
        return None
    content = _attr(html_text[start:end + 1], "content") or ""
    return content or None


def is_print_reftest(rel: str) -> bool:
    if "print" in rel.split("/"):
        return True
    filename = rel.rsplit("/", 1)[-1]
    stem = filename.rsplit(".", 1)[0]
    if "-" in stem:
        tail = stem.rsplit("-", 1)[1].split(".")[0]
        return tail == "print"
    return False


def enumerate_reftest_cases(corpus_dir: Path, skip_list: list[str],
                            include_canvas=False, include_render_domains=True) -> list[dict]:
    corpus_dir = Path(corpus_dir)
    if not corpus_dir.is_dir():
        raise ToolError(f"reftest 语料目录不存在: {corpus_dir}")
    cases = []
    for path in sorted(corpus_dir.rglob("*")):
        if not path.is_file() or path.suffix.lower() not in (".html", ".htm", ".xht"):
            continue
        rel = path.relative_to(corpus_dir).as_posix()
        if should_skip(rel, skip_list, include_canvas, include_render_domains):
            continue
        stem = path.stem
        if stem.endswith("-ref") or stem.endswith("-reference") or stem.endswith("-notref") or "-notref" in stem:
            continue
        try:
            text = path.read_bytes().decode("utf-8", errors="replace")
        except OSError:
            continue
        links = extract_reftest_links(text)
        if not links:
            continue
        refs = []
        for link in links:
            raw_ref = link["href"].split("?", 1)[0].strip()
            if raw_ref == "about:blank":
                refs.append({"href": raw_ref, "relation": link["relation"]})
                continue
            if raw_ref.startswith("/"):
                ref_path = corpus_dir / raw_ref.lstrip("/")
            else:
                ref_path = (path.parent / raw_ref)
            if ref_path.is_file():
                refs.append({"href": link["href"], "relation": link["relation"]})
        if not refs:
            continue
        viewport_match = re.search(
            r'<meta[^>]*name\s*=\s*["\']?viewport["\']?[^>]*>', text, re.I)
        viewport = _attr(viewport_match.group(0), "content") if viewport_match else None
        cases.append({
            "id": rel, "url": "/" + rel, "type": "reftest",
            "references": refs, "fuzzy": parse_fuzzy_meta(text),
            "is_print": is_print_reftest(rel), "viewport": viewport,
            "reftest_wait": "reftest-wait" in text,
        })
    return cases


def plan_reftest_cases(cases: list[dict], total_shards: int) -> dict:
    try:
        from wptfyi_integrity import plan_shards
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_integrity import plan_shards
    plan = plan_shards(cases, total_shards, hash_mode="reftest_id")
    plan["case_metadata"] = {
        c["url"]: {
            "type": c.get("type", "reftest"),
            "references": c.get("references", []),
            "fuzzy": c.get("fuzzy"), "is_print": bool(c.get("is_print")),
            "source": c.get("source"), "timeout": c.get("timeout"),
            "testdriver": bool(c.get("testdriver", False)),
            "viewport": c.get("viewport"), "reftest_wait": bool(c.get("reftest_wait", False)),
            "title": c.get("title"),
        }
        for c in cases
    }
    return plan


def audit_reftest_shards(plan: dict, results_dir: Path, binding: dict | None = None,
                         require_binding: bool = False) -> dict:
    try:
        from wptfyi_integrity import (
            BINDING_SHARED_FIELDS, sha256_file, validate_binding, validate_plan,
        )
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_integrity import (
            BINDING_SHARED_FIELDS, sha256_file, validate_binding, validate_plan,
        )
    validate_plan(plan)
    if binding is not None:
        validate_binding(binding)
    results_dir = Path(results_dir)
    diagnostics = []
    missing_shards = []
    meta_bindings = {}
    meta_problems = []
    for shard in plan["shards"]:
        number = shard["shard"]
        meta_path = results_dir / f"reftest-upstream-shard-{number}.meta.json"
        if not meta_path.is_file():
            continue
        try:
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
            meta_problems.append({"shard": number, "reason": "invalid_meta", "detail": str(error)})
            continue
        if meta.get("shard") != number or meta.get("status") != "complete":
            meta_problems.append({"shard": number, "reason": "incomplete_meta"})
            continue
        for field in ("started_at", "finished_at", "artifact", "artifact_sha256", "binding"):
            if not meta.get(field):
                meta_problems.append({"shard": number, "reason": "meta_missing_field",
                                      "detail": field})
                break
        else:
            try:
                validate_binding(meta["binding"])
            except ToolError as error:
                meta_problems.append({"shard": number, "reason": "meta_binding_invalid",
                                      "detail": error.message})
                continue
            artifact_path = results_dir / str(meta["artifact"])
            if not artifact_path.is_file() or sha256_file(artifact_path) != meta["artifact_sha256"]:
                meta_problems.append({"shard": number, "reason": "artifact_sha_mismatch"})
                continue
            if binding is not None and any(
                str(meta["binding"].get(f)) != str(binding.get(f))
                for f in BINDING_SHARED_FIELDS
            ):
                meta_problems.append({"shard": number, "reason": "binding_mismatch"})
            meta_bindings[number] = meta["binding"]
    if require_binding:
        for shard in plan["shards"]:
            if shard["shard"] not in meta_bindings:
                meta_problems.append({"shard": shard["shard"], "reason": "missing_binding_meta"})
    if len(meta_bindings) > 1:
        first = next(iter(meta_bindings.values()))
        for num, bnd in meta_bindings.items():
            if any(str(bnd.get(f)) != str(first.get(f)) for f in BINDING_SHARED_FIELDS):
                meta_problems.append({"shard": num, "reason": "binding_mismatch_across_shards"})
    diagnostics.extend(meta_problems)
    ledger = {
        "planned": plan["case_count"], "received": 0, "unique_received": 0,
        "ordinary_pass": 0, "strict_credible_pass": 0, "near_solid_passed": 0,
        "near_pass_passed": 0, "passed_not_strict": 0, "failed": 0,
        "missing": 0, "out_of_plan": 0, "duplicate": 0, "invalid_entries": 0,
    }
    received: set[str] = set()
    for shard in plan["shards"]:
        number = shard["shard"]
        path = results_dir / f"reftest-upstream-shard-{number}.json"
        if not path.is_file() or not path.read_bytes().strip():
            missing_shards.append(number)
            diagnostics.append({"shard": number, "reason": "missing_or_empty_artifact"})
            ledger["missing"] += shard["case_count"]
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
            diagnostics.append({"shard": number, "reason": "invalid_json", "detail": str(error)})
            missing_shards.append(number)
            ledger["missing"] += shard["case_count"]
            continue
        if not isinstance(data, dict) or data.get("kind") != "reftest" or not isinstance(data.get("results"), list):
            diagnostics.append({"shard": number, "reason": "invalid_reftest_payload"})
            missing_shards.append(number)
            ledger["missing"] += shard["case_count"]
            continue
        entries = data["results"]
        if data.get("total") is not None and data["total"] != len(entries):
            diagnostics.append({"shard": number, "reason": "total_count_mismatch",
                                "detail": f"{data.get('total')} != {len(entries)}"})
        if data.get("passed") is not None and data.get("failed") is not None:
            if data["passed"] + data["failed"] != len(entries):
                diagnostics.append({"shard": number, "reason": "pass_fail_count_mismatch"})
        planned_ids = set(shard["case_ids"])
        local_seen: set[str] = set()
        for entry in entries:
            if not isinstance(entry, dict) or not isinstance(entry.get("id"), str) or not isinstance(entry.get("passed"), bool):
                diagnostics.append({"shard": number, "reason": "invalid_entry"})
                ledger["invalid_entries"] += 1
                continue
            for field in ("strict_passed", "test_near_solid"):
                if field in entry and not isinstance(entry[field], bool):
                    diagnostics.append({"shard": number, "reason": "invalid_entry_field",
                                        "detail": f"{entry.get('id')} {field}"})
                    ledger["invalid_entries"] += 1
            url = entry["id"] if entry["id"].startswith("/") else "/" + entry["id"]
            if url not in planned_ids:
                diagnostics.append({"shard": number, "reason": "out_of_plan_case", "detail": url})
                ledger["out_of_plan"] += 1
                continue
            if url in local_seen:
                diagnostics.append({"shard": number, "reason": "duplicate_case", "detail": url})
                ledger["duplicate"] += 1
                continue
            if url in received:
                diagnostics.append({"shard": number, "reason": "duplicate_across_shards", "detail": url})
                ledger["duplicate"] += 1
                continue
            local_seen.add(url)
            received.add(url)
            passed = entry["passed"]
            strict = entry.get("strict_passed")
            near_solid = bool(entry.get("test_near_solid", False))
            if passed:
                ledger["ordinary_pass"] += 1
                if near_solid:
                    ledger["near_solid_passed"] += 1
                if strict is True and not near_solid:
                    ledger["strict_credible_pass"] += 1
                elif strict is False or not strict:
                    ledger["near_pass_passed"] += 1
                if strict is not True:
                    ledger["passed_not_strict"] += 1
            else:
                ledger["failed"] += 1
        missing_ids = sorted(planned_ids - local_seen)
        if missing_ids:
            diagnostics.append({"shard": number, "reason": "missing_cases",
                                "detail": f"{len(missing_ids)} cases"})
            ledger["missing"] += len(missing_ids)
    ledger["received"] = len(received)
    ledger["unique_received"] = len(received)
    planned = set(plan["cases"])
    if received != planned:
        diagnostics.append({"shard": None, "reason": "union_not_equal_plan",
                            "detail": f"received {len(received)} != planned {len(planned)}"})
    complete = not diagnostics and not missing_shards and received == planned
    return {
        "schema": AUDIT_SCHEMA,
        "plan_id": plan["plan_id"],
        "complete": complete,
        "publishable": complete,
        "missing_shards": sorted(missing_shards),
        "diagnostics": diagnostics,
        "ledger": ledger,
        "binding": binding or (next(iter(meta_bindings.values())) if meta_bindings else None),
        "binding_present": bool(binding or meta_bindings),
    }


def audit_shard_set(results_dir: Path, total_shards: int = 6) -> dict:
    """无独立计划的历史六片审计：校验分片哈希、并集/重复与账本，不声称计划覆盖。"""
    results_dir = Path(results_dir)
    diagnostics = []
    ledger = {
        "planned": 0, "received": 0, "unique_received": 0,
        "ordinary_pass": 0, "strict_credible_pass": 0, "near_solid_passed": 0,
        "near_pass_passed": 0, "passed_not_strict": 0, "failed": 0,
        "missing": 0, "out_of_plan": 0, "duplicate": 0, "invalid_entries": 0,
    }
    received: set[str] = set()
    missing_shards = []
    counts = []
    for number in range(1, total_shards + 1):
        path = results_dir / f"reftest-upstream-shard-{number}.json"
        if not path.is_file() or not path.read_bytes().strip():
            missing_shards.append(number)
            diagnostics.append({"shard": number, "reason": "missing_or_empty_artifact"})
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
            diagnostics.append({"shard": number, "reason": "invalid_json", "detail": str(error)})
            continue
        if not isinstance(data, dict) or data.get("kind") != "reftest" or not isinstance(data.get("results"), list):
            diagnostics.append({"shard": number, "reason": "invalid_reftest_payload"})
            continue
        entries = data["results"]
        counts.append({"shard": number, "count": len(entries), "declared_total": data.get("total")})
        if data.get("total") is not None and data["total"] != len(entries):
            diagnostics.append({"shard": number, "reason": "total_count_mismatch"})
        local_seen = set()
        for entry in entries:
            if not isinstance(entry, dict) or not isinstance(entry.get("id"), str) or not isinstance(entry.get("passed"), bool):
                diagnostics.append({"shard": number, "reason": "invalid_entry"})
                ledger["invalid_entries"] += 1
                continue
            case_id = entry["id"]
            expected = _fnv1a64(case_id) % total_shards + 1
            if expected != number:
                diagnostics.append({"shard": number, "reason": "wrong_shard", "detail": case_id})
            if case_id in local_seen or case_id in received:
                diagnostics.append({"shard": number, "reason": "duplicate_case", "detail": case_id})
                ledger["duplicate"] += 1
                continue
            local_seen.add(case_id)
            received.add(case_id)
            passed = entry["passed"]
            near_solid = bool(entry.get("test_near_solid", False))
            strict = entry.get("strict_passed")
            if passed:
                ledger["ordinary_pass"] += 1
                if near_solid:
                    ledger["near_solid_passed"] += 1
                if strict is True and not near_solid:
                    ledger["strict_credible_pass"] += 1
                if strict is not True:
                    ledger["near_pass_passed"] += 1
                    ledger["passed_not_strict"] += 1
            else:
                ledger["failed"] += 1
    ledger["received"] = len(received)
    ledger["unique_received"] = len(received)
    complete = not diagnostics and not missing_shards and len(counts) == total_shards
    return {
        "schema": "zeroweb-wpt-reftest-shard-set-audit/v1",
        "complete": complete,
        "publishable": False,
        "plan_coverage_verified": False,
        "reason": "无独立计划；仅证明分片哈希/并集/重复/账本，不证明覆盖计划集合",
        "missing_shards": missing_shards,
        "diagnostics": diagnostics,
        "shard_counts": counts,
        "ledger": ledger,
    }


def cmd_audit_shard_set(args) -> None:
    report = audit_shard_set(Path(args.results), args.total)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"reftest shard-set 审计: {args.out} complete={report['complete']} "
          f"ledger={report['ledger']}")
    if not report["complete"]:
        raise SystemExit(2)


def cmd_plan(args) -> None:
    if bool(args.corpus) == bool(args.manifest):
        raise ToolError("--corpus 与 --manifest 必须二选一")
    if args.manifest:
        try:
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        except ImportError:
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        manifest = _load_json_bytes(Path(args.manifest).read_bytes(), args.manifest)
        cases = [c for c in enumerate_manifest_cases(manifest) if c["type"] == "reftest"]
    else:
        skip_list = load_skip_list(Path(args.skip_list)) if args.skip_list else []
        cases = enumerate_reftest_cases(
            Path(args.corpus), skip_list,
            include_canvas=args.include_canvas,
            include_render_domains=not args.no_render_domains,
        )
    if not cases:
        raise ToolError("reftest 语料未枚举到任何 case")
    plan = plan_reftest_cases(cases, args.total)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(plan, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    counts = [s["case_count"] for s in plan["shards"]]
    print(f"reftest 分片计划: {args.out} cases={len(cases)} shards={counts} hash=fnv1a64-id")


def cmd_audit(args) -> None:
    plan = json.loads(Path(args.plan).read_text(encoding="utf-8"))
    binding = json.loads(Path(args.binding).read_text(encoding="utf-8")) if args.binding else None
    report = audit_reftest_shards(plan, Path(args.results), binding, args.require_binding)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"reftest 审计: {args.out} complete={report['complete']} "
          f"missing_shards={report['missing_shards']} ledger={report['ledger']}")
    if not report["complete"]:
        raise SystemExit(2)


def corpus_digest(corpus_dir: Path) -> str:
    digest = hashlib.sha256()
    root = Path(corpus_dir)
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(root).as_posix().encode("utf-8")
        digest.update(rel + b"\0")
        digest.update(_sha256(path.read_bytes()).encode("ascii") + b"\n")
    return digest.hexdigest()


def cmd_meta(args) -> None:
    try:
        from wptfyi_integrity import AGGREGATOR_VERSION, sha256_file
    except ImportError:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from wptfyi_integrity import AGGREGATOR_VERSION, sha256_file
    import os
    results_dir = Path(args.results)
    artifact = f"reftest-upstream-shard-{args.shard}.json"
    artifact_path = results_dir / artifact
    status = args.status
    if not artifact_path.is_file() or not artifact_path.read_bytes().strip():
        status = "invalid_artifact"
    try:
        data = json.loads(artifact_path.read_text(encoding="utf-8"))
        if not isinstance(data, dict) or data.get("kind") != "reftest" or not isinstance(data.get("results"), list):
            status = "invalid_artifact"
    except Exception:
        status = "invalid_artifact"
    binding = {
        "source_commit": args.source_commit or os.environ.get("GITHUB_SHA", ""),
        "source_tree": args.source_tree,
        "runner_sha256": sha256_file(Path(args.runner)),
        "backend": args.backend, "feature": args.feature,
        "corpus_revision": args.corpus_revision,
        "corpus_digest": corpus_digest(Path(args.corpus)) if not args.corpus_digest else args.corpus_digest,
        "manifest_sha256": sha256_file(Path(args.plan)),
        "aggregator_version": AGGREGATOR_VERSION,
        "ci_run_id": args.ci_run_id or os.environ.get("GITHUB_RUN_ID", "local"),
        "ci_job_id": args.ci_job_id or f"{os.environ.get('GITHUB_JOB', 'local')}-{args.shard}",
        "ci_attempt": args.ci_attempt or os.environ.get("GITHUB_RUN_ATTEMPT", "1"),
    }
    meta = {
        "shard": args.shard, "status": status,
        "started_at": args.started_at, "finished_at": args.finished_at,
        "artifact": artifact, "artifact_sha256": sha256_file(artifact_path),
        "binding": binding,
    }
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(meta, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"reftest shard meta: {args.out} status={status}")
    if status != "complete":
        raise SystemExit(2)


def run_self_test() -> None:
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        corpus = root / "corpus"
        (corpus / "css").mkdir(parents=True)
        (corpus / "skipped").mkdir()
        (corpus / "css" / "a.html").write_text(
            '<link rel="match" href="a-ref.html"><!-- <link rel="match" href="bad.html"> -->')
        (corpus / "css" / "a-ref.html").write_text("ref")
        (corpus / "css" / "b.xht").write_text(
            '<link rel="mismatch" href="b-ref.html"><meta name="fuzzy" content="0-1;0-10">')
        (corpus / "css" / "b-ref.html").write_text("ref")
        (corpus / "css" / "nolink.html").write_text("nothing")
        (corpus / "css" / "missingref.html").write_text('<link rel="match" href="no-such.html">')
        (corpus / "css" / "badcomment.html").write_text(
            '<!-- comment --!><link rel="match" href="a-ref.html">')
        (corpus / "skipped" / "s.html").write_text('<link rel="match" href="a-ref.html">')
        skip_list = ["skipped/"]
        cases = enumerate_reftest_cases(corpus, skip_list, include_render_domains=True)
        assert [c["id"] for c in cases] == ["css/a.html", "css/b.xht"], cases
        assert cases[0]["references"][0]["relation"] == "=="
        assert cases[1]["references"][0]["relation"] == "!="
        assert cases[1]["fuzzy"] == "0-1;0-10"
        for i in range(10):
            (corpus / "css" / f"extra-{i}.html").write_text(
                '<link rel="match" href="a-ref.html">')
        cases = enumerate_reftest_cases(corpus, skip_list, include_render_domains=True)
        plan = plan_reftest_cases(cases, 6)
        import wptfyi_integrity as wi
        wi.validate_plan(plan)
        for shard in plan["shards"]:
            assert shard["case_count"] == len(shard["case_ids"])
        # Rust case_shard_matches 对原始 id（无前导 /）做 FNV-1a 64
        for case in cases:
            expected = _fnv1a64(case["id"]) % 6 + 1
            assert any(case["url"] in s["case_ids"] for s in plan["shards"] if s["shard"] == expected)
        results = root / "results"
        results.mkdir()
        passed_count = failed_count = 0
        for shard in plan["shards"]:
            entries = []
            for index, url in enumerate(shard["case_ids"]):
                passed = index % 2 == 0
                entries.append({
                    "id": url.lstrip("/"), "passed": passed,
                    "strict_passed": passed, "test_near_solid": False,
                })
                passed_count += int(passed)
                failed_count += int(not passed)
            (results / f"reftest-upstream-shard-{shard['shard']}.json").write_text(json.dumps({
                "kind": "reftest", "total": len(entries),
                "passed": sum(1 for e in entries if e["passed"]),
                "failed": sum(1 for e in entries if not e["passed"]),
                "results": entries,
            }))
        audit = audit_reftest_shards(plan, results)
        assert audit["complete"] and audit["publishable"], audit
        assert audit["ledger"]["planned"] == len(cases)
        assert audit["ledger"]["received"] == len(cases)
        assert audit["ledger"]["ordinary_pass"] == passed_count
        assert audit["ledger"]["failed"] == failed_count
        assert audit["ledger"]["strict_credible_pass"] == passed_count
        assert not audit["binding_present"]
        # near-solid/非严格通过不计入 strict credible
        near = next(shard for shard in plan["shards"] if shard["case_count"] > 0)
        for shard in plan["shards"]:
            entries = []
            for url in shard["case_ids"]:
                if shard["shard"] == near["shard"]:
                    entries.append({"id": url.lstrip("/"), "passed": True,
                                    "strict_passed": False, "test_near_solid": True})
                else:
                    entries.append({"id": url.lstrip("/"), "passed": True,
                                    "strict_passed": True, "test_near_solid": False})
            (results / f"reftest-upstream-shard-{shard['shard']}.json").write_text(json.dumps({
                "kind": "reftest", "total": len(entries),
                "passed": len(entries), "failed": 0, "results": entries,
            }))
        audit = audit_reftest_shards(plan, results)
        assert audit["complete"]
        assert audit["ledger"]["near_solid_passed"] == near["case_count"]
        # 每片 meta 绑定同 SHA/runner/计划，缺绑定 meta 时 require_binding 拒绝
        import wptfyi_integrity as wi2
        bnd = {
            "source_commit": "1" * 40, "source_tree": "2" * 40,
            "runner_sha256": "3" * 64, "backend": "cpu", "feature": "v8",
            "corpus_revision": "4" * 40, "corpus_digest": "5" * 64,
            "manifest_sha256": "6" * 64, "aggregator_version": wi2.AGGREGATOR_VERSION,
            "ci_run_id": "9", "ci_job_id": "job", "ci_attempt": "1",
        }
        metas = []
        for shard in plan["shards"]:
            art = results / f"reftest-upstream-shard-{shard['shard']}.json"
            meta = {
                "shard": shard["shard"], "status": "complete",
                "started_at": "2026-12-28T00:00:00Z", "finished_at": "2026-12-28T00:01:00Z",
                "artifact": art.name, "artifact_sha256": wi2.sha256_file(art),
                "binding": {**bnd, "ci_job_id": f"job-{shard['shard']}"},
            }
            mp = results / f"reftest-upstream-shard-{shard['shard']}.meta.json"
            mp.write_text(json.dumps(meta)); metas.append(mp)
        audit = audit_reftest_shards(plan, results, require_binding=True)
        assert audit["complete"] and audit["binding_present"], audit
        metas[0].unlink()
        audit = audit_reftest_shards(plan, results, require_binding=True)
        assert not audit["complete"]
        metas[0].write_text(json.dumps({
            "shard": 1, "status": "complete",
            "started_at": "2026-12-28T00:00:00Z", "finished_at": "2026-12-28T00:01:00Z",
            "artifact": "reftest-upstream-shard-1.json",
            "artifact_sha256": wi2.sha256_file(results / "reftest-upstream-shard-1.json"),
            "binding": {**bnd, "ci_job_id": "job-1"},
        }))
        assert audit["ledger"]["near_pass_passed"] == near["case_count"]
        assert audit["ledger"]["passed_not_strict"] == near["case_count"]
        assert audit["ledger"]["strict_credible_pass"] == len(cases) - near["case_count"]
        shard_audit = audit_shard_set(results, 6)
        assert shard_audit["complete"] and not shard_audit["publishable"]
        assert shard_audit["plan_coverage_verified"] is False
        assert shard_audit["ledger"]["received"] == len(cases)
        # 缺片/空文件/截断/计划外/重复/总数不符
        target = results / "reftest-upstream-shard-2.json"
        saved = target.read_text()
        target.unlink()
        audit = audit_reftest_shards(plan, results)
        assert not audit["complete"] and 2 in audit["missing_shards"]
        target.write_text("")
        assert not audit_reftest_shards(plan, results)["complete"]
        target.write_text("{bad")
        assert not audit_reftest_shards(plan, results)["complete"]
        shard1 = next(shard for shard in plan["shards"] if shard["case_count"] > 0)
        (results / "reftest-upstream-shard-1.json").write_text(json.dumps({
            "kind": "reftest", "total": 1, "passed": 1, "failed": 0,
            "results": [{"id": shard1["case_ids"][0].lstrip("/"), "passed": True,
                         "strict_passed": True, "test_near_solid": False}],
        }))
        target.write_text(saved)
        audit = audit_reftest_shards(plan, results)
        reasons = {d["reason"] for d in audit["diagnostics"]}
        assert "out_of_plan_case" in reasons or "missing_cases" in reasons, reasons
        assert not audit["complete"]
    print("wptfyi_reftest self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--corpus")
    p.add_argument("--manifest")
    p.add_argument("--skip-list", default="")
    p.add_argument("--total", type=int, default=6)
    p.add_argument("--include-canvas", action="store_true")
    p.add_argument("--no-render-domains", action="store_true")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_plan)
    p = sub.add_parser("audit")
    p.add_argument("--plan", required=True)
    p.add_argument("--results", required=True)
    p.add_argument("--binding", default="")
    p.add_argument("--require-binding", action="store_true")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_audit)
    p = sub.add_parser("meta")
    p.add_argument("--shard", type=int, required=True)
    p.add_argument("--results", required=True)
    p.add_argument("--plan", required=True)
    p.add_argument("--corpus", required=True)
    p.add_argument("--corpus-revision", required=True)
    p.add_argument("--corpus-digest")
    p.add_argument("--runner", required=True)
    p.add_argument("--backend", default="cpu")
    p.add_argument("--feature", default="v8")
    p.add_argument("--source-commit")
    p.add_argument("--source-tree", required=True)
    p.add_argument("--ci-run-id")
    p.add_argument("--ci-job-id")
    p.add_argument("--ci-attempt")
    p.add_argument("--started-at", required=True)
    p.add_argument("--finished-at", required=True)
    p.add_argument("--status", default="complete")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_meta)
    p = sub.add_parser("audit-shard-set")
    p.add_argument("--results", required=True)
    p.add_argument("--total", type=int, default=6)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_audit_shard_set)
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
