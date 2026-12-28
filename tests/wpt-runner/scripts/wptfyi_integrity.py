#!/usr/bin/env python3
"""WPT 同版本结果完整性（M2）：精确身份、分片计划/聚合与缺片诊断。"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
PLAN_SCHEMA = "zeroweb-wpt-shard-plan/v1"
AGG_SCHEMA = "zeroweb-wpt-shard-aggregate/v1"
AGGREGATOR_VERSION = "zeroweb-wpt-aggregator/v1"
_FULL_SHA_RE = re.compile(r"^[0-9a-f]{40}$")
_SLICE_RE = re.compile(r"^\d+-(?:\d+|last)$")
_VARIANT_RULES = (
    (".any.sharedworker.js", (".any.sharedworker.html",)),
    (".any.serviceworker.js", (".any.serviceworker.html",)),
    (".any.worker.js", (".any.worker.html",)),
    (".any.js", (".any.html", ".any.worker.html")),
    (".window.js", (".window.html",)),
    (".sharedworker.js", (".sharedworker.html",)),
    (".serviceworker.js", (".serviceworker.html",)),
    (".worker.js", (".worker.html",)),
)


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def _sha256_bytes(payload: bytes) -> str:
    return hashlib.sha256(payload).hexdigest()


def sha256_file(path: Path) -> str:
    return _sha256_bytes(Path(path).read_bytes())


def normalize_url(path: str) -> str:
    return path if path.startswith("/") else "/" + path


def split_url(url: str) -> tuple[str, str]:
    base, sep, query = url.partition("?")
    return base, (query if sep else "")


def is_numeric_slice_query(query: str) -> bool:
    return bool(_SLICE_RE.fullmatch(query)) and not query.startswith("0-")


def slice_range(query: str) -> tuple[int, int] | None:
    if not is_numeric_slice_query(query):
        return None
    start_s, _, end_s = query.partition("-")
    start = int(start_s)
    if start < 1:
        return None
    if end_s == "last":
        return (start, 10**12)
    end = int(end_s)
    return (start, end) if end >= start else None


def merge_slice_groups(summary: dict) -> tuple[dict[str, dict], list[str]]:
    """仅合并同 base 内计划可证明互斥的数字切片；普通 query 保留原键。"""
    bases: dict[str, list[tuple[str, int, int]]] = {}
    diagnostics: list[str] = []
    for path, entry in summary.items():
        base, query = split_url(path)
        if not query:
            continue
        rng = slice_range(query)
        if rng is None:
            continue
        bases.setdefault(base, []).append((path, rng[0], rng[1]))
    merged: dict[str, dict] = {}
    for base, items in bases.items():
        ordered = sorted(items, key=lambda item: (item[1], item[2], item[0]))
        overlap = False
        for prev, cur in zip(ordered, ordered[1:]):
            if cur[1] <= prev[2]:
                overlap = True
                diagnostics.append(f"切片重叠不可合并: {prev[0]} 与 {cur[0]}")
        if overlap or len({item[0] for item in ordered}) != len(items):
            continue
        total = sum(summary[path]["c"][1] for path, _, _ in ordered)
        passes = sum(summary[path]["c"][0] for path, _, _ in ordered)
        full = all(summary[path]["s"] in ("O", "P") for path, _, _ in ordered)
        merged[base] = {
            "paths": [path for path, _, _ in ordered],
            "total": total,
            "passes": passes,
            "full_pass": full,
        }
    return merged, diagnostics


def variant_candidates_exact(url: str) -> list[str]:
    base, query = split_url(url)
    suffix_q = f"?{query}" if query else ""
    for suffix, variants in _VARIANT_RULES:
        if base.endswith(suffix):
            stem = base[: -len(suffix)]
            return [stem + v + suffix_q for v in variants]
    return []


def canonical_identity(wpt_sha: str, test_type: str, url: str, subtest: str | None = None) -> str:
    if not _FULL_SHA_RE.fullmatch(wpt_sha or ""):
        raise ToolError(f"规范身份需要完整 40 位 SHA: {wpt_sha!r}")
    url = normalize_url(url)
    sub = "*" if subtest is None else subtest
    return f"{wpt_sha}|{test_type}|{url}|{sub}"


def map_runner_case(name: str, manifest_urls: set[str], explicit_variant: str | None = None):
    """把 runner case 映射到精确 manifest URL；有歧义时不折叠、不择优选 window。"""
    name = normalize_url(name)
    if name in manifest_urls:
        return name, "exact"
    if "?" in name:
        return None, "unresolved_query_variant"
    candidates = variant_candidates_exact(name)
    present = [cand for cand in candidates if cand in manifest_urls]
    if explicit_variant:
        explicit = [cand for cand in present if explicit_variant in cand]
        if len(explicit) == 1:
            return explicit[0], "explicit_variant"
        return None, "unresolved_variant"
    if len(present) == 1:
        return present[0], "source_variant"
    if len(present) > 1:
        return None, "ambiguous_variant"
    return None, "not_in_manifest"


def prefix_boundary_match(case_url: str, prefix: str) -> bool:
    """目录前缀按路径边界匹配：/html/forms 不匹配 /html/forms-extra。"""
    path = normalize_url(case_url).split("?", 1)[0]
    pref = "/" + prefix.strip("/")
    return path == pref or path.startswith(pref + "/")


def parse_filter_branches(spec: str) -> list[str]:
    return [part.strip() for part in (spec or "").split("|") if part.strip()]


def filter_matches_boundary(case_url: str, spec: str) -> bool:
    for branch in parse_filter_branches(spec):
        if branch.endswith("/") or "." not in branch.rsplit("/", 1)[-1]:
            if prefix_boundary_match(case_url, branch):
                return True
        else:
            path = normalize_url(case_url)
            if branch in path:
                return True
    return False


def _fnv1a64(text: str) -> int:
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def _shard_index(case_id: str, total_shards: int, hash_mode: str) -> int:
    raw = case_id.lstrip("/") if hash_mode == "reftest_id" else case_id
    return _fnv1a64(raw) % total_shards + 1


def plan_shards(cases: list[dict], total_shards: int, hash_mode: str = "url") -> dict:
    if total_shards <= 0:
        raise ToolError("分片总数必须为正")
    if hash_mode not in ("url", "reftest_id"):
        raise ToolError(f"未知 hash_mode: {hash_mode}")
    ids = []
    for case in cases:
        case_id = case if isinstance(case, str) else (case.get("id") or case.get("url"))
        if not isinstance(case_id, str) or not case_id:
            raise ToolError(f"计划用例缺 id/url: {case!r}")
        ids.append(normalize_url(case_id))
    if not ids:
        raise ToolError("分片计划不能为空")
    if len(set(ids)) != len(ids):
        raise ToolError("分片计划存在重复用例 ID")
    by_shard: dict[int, list[str]] = {i: [] for i in range(1, total_shards + 1)}
    for case_id in sorted(ids):
        index = _shard_index(case_id, total_shards, hash_mode)
        by_shard[index].append(case_id)
    shards = []
    for index in range(1, total_shards + 1):
        case_ids = by_shard[index]
        digest = _sha256_bytes(("\n".join(case_ids) + "\n").encode()) if case_ids else _sha256_bytes(b"")
        shards.append({"shard": index, "case_count": len(case_ids),
                       "case_ids_sha256": digest, "case_ids": case_ids})
    plan_core = {"total_shards": total_shards, "cases": sorted(ids), "hash_mode": hash_mode}
    plan_id = _sha256_bytes(json.dumps(plan_core, sort_keys=True, separators=(",", ":")).encode())
    return {
        "schema": PLAN_SCHEMA,
        "plan_id": plan_id,
        "total_shards": total_shards,
        "hash_mode": hash_mode,
        "case_count": len(ids),
        "cases": sorted(ids),
        "shards": shards,
    }


def validate_plan(plan: dict) -> None:
    if not isinstance(plan, dict) or plan.get("schema") != PLAN_SCHEMA:
        raise ToolError("分片计划 schema 非法")
    total = plan.get("total_shards")
    cases = plan.get("cases")
    shards = plan.get("shards")
    if not isinstance(total, int) or total <= 0 or not isinstance(cases, list) or not isinstance(shards, list):
        raise ToolError("分片计划形状非法")
    if len(shards) != total:
        raise ToolError("分片数量与 total_shards 不符")
    hash_mode = plan.get("hash_mode", "url")
    if hash_mode not in ("url", "reftest_id"):
        raise ToolError(f"未知 hash_mode: {hash_mode}")
    union: list[str] = []
    for expected, shard in enumerate(shards, 1):
        if shard.get("shard") != expected or not isinstance(shard.get("case_ids"), list):
            raise ToolError(f"分片 {expected} 形状/编号非法")
        if shard.get("case_count") != len(shard["case_ids"]):
            raise ToolError(f"分片 {expected} case_count 不一致")
        for case_id in shard["case_ids"]:
            if _shard_index(case_id, total, hash_mode) != expected:
                raise ToolError(f"分片 {expected} 含有不属于该片的用例 {case_id}")
        union.extend(shard["case_ids"])
    if len(union) != len(set(union)):
        raise ToolError("分片计划用例重复（交集非空）")
    if sorted(union) != sorted(cases):
        raise ToolError("分片计划并集不等于计划集合")
    core = {"total_shards": total, "cases": sorted(cases), "hash_mode": hash_mode}
    plan_id = _sha256_bytes(json.dumps(core, sort_keys=True, separators=(",", ":")).encode())
    if plan.get("plan_id") != plan_id:
        raise ToolError("分片计划 plan_id 校验失败")


BINDING_SHARED_FIELDS = (
    "source_commit", "source_tree", "runner_sha256", "backend", "feature",
    "corpus_revision", "corpus_digest", "manifest_sha256", "aggregator_version",
    "ci_run_id", "ci_attempt",
)
BINDING_PER_SHARD_FIELDS = ("ci_job_id",)
_SHA256_FIELDS = ("runner_sha256", "corpus_digest", "manifest_sha256")


def validate_binding(binding: dict) -> None:
    if not isinstance(binding, dict):
        raise ToolError("binding 须为对象")
    for field in BINDING_SHARED_FIELDS + BINDING_PER_SHARD_FIELDS:
        value = binding.get(field)
        if value is None or str(value).strip() == "":
            raise ToolError(f"binding 缺字段 {field}")
        if not isinstance(value, (str, int)) or isinstance(value, bool):
            raise ToolError(f"binding.{field} 类型非法")
    if not _FULL_SHA_RE.fullmatch(str(binding["source_commit"])):
        raise ToolError("binding.source_commit 须为 40 位 SHA")
    if not _FULL_SHA_RE.fullmatch(str(binding["corpus_revision"])):
        raise ToolError("binding.corpus_revision 须为 40 位 SHA")
    for field in _SHA256_FIELDS:
        if not re.fullmatch(r"[0-9a-f]{64}", str(binding[field])):
            raise ToolError(f"binding.{field} 须为 sha256")
    if binding["aggregator_version"] != AGGREGATOR_VERSION:
        raise ToolError(f"aggregator_version 不符: {binding['aggregator_version']}")


_AUX_JSON_NAMES = frozenset({
    "reftest-plan.json", "reftest-audit.json", "aligned-lock.json",
    "aligned-lock-current.json", "aligned-lock-drift.json",
})


def runner_result_files(directory: Path) -> list[Path]:
    """只列 runner --json 结果文件，跳过计划/审计/meta 等基础设施 JSON。"""
    files = []
    for path in sorted(Path(directory).glob("*.json")):
        name = path.name
        if name in _AUX_JSON_NAMES or name.endswith(".meta.json"):
            continue
        if name.startswith("aligned-lock"):
            continue
        files.append(path)
    return files


def load_raw_results(path: Path, test_type: str = "testharness") -> list[dict]:
    raw = Path(path).read_bytes()
    if not raw.strip():
        raise ToolError("empty_artifact")
    try:
        data = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ToolError(f"invalid_json: {error}") from error
    if test_type == "reftest" or (isinstance(data, dict) and data.get("kind") == "reftest"):
        if not isinstance(data, dict) or not isinstance(data.get("results"), list):
            raise ToolError("invalid_reftest")
        records = []
        for entry in data["results"]:
            if not isinstance(entry, dict) or not isinstance(entry.get("id"), str) or not isinstance(entry.get("passed"), bool):
                raise ToolError(f"invalid_reftest_entry: {entry!r}")
            records.append({
                "url": normalize_url(entry["id"]),
                "type": "reftest",
                "subtests": [{"name": None, "status": "Pass" if entry["passed"] else "Fail", "message": None}],
            })
        return records
    if not isinstance(data, list):
        raise ToolError("invalid_testharness")
    records = []
    for entry in data:
        if not isinstance(entry, list) or len(entry) != 2 or not isinstance(entry[0], str) or not isinstance(entry[1], list):
            raise ToolError(f"invalid_case_entry: {entry!r}")
        subtests = []
        for sub in entry[1]:
            if not isinstance(sub, dict) or not isinstance(sub.get("name"), str) or not isinstance(sub.get("status"), str):
                raise ToolError(f"invalid_subtest: {sub!r}")
            subtests.append({"name": sub["name"], "status": sub["status"], "message": sub.get("message")})
        records.append({"url": normalize_url(entry[0]), "type": test_type, "subtests": subtests})
    return records


def canonicalize_attempts(attempts: list[dict], wpt_sha: str, manifest_urls: set[str] | None = None) -> dict:
    """合并多次尝试并按精确身份去重；冲突保留证据、标记待复跑。"""
    resolved: dict[str, dict] = {}
    conflicts: dict[str, dict] = {}
    unresolved: list[dict] = []
    duplicates: list[dict] = []
    for attempt in attempts:
        source = attempt.get("source", "<attempt>")
        for record in attempt.get("cases", []):
            url = normalize_url(record["url"])
            if manifest_urls is not None:
                mapped, how = map_runner_case(url, manifest_urls, attempt.get("variant"))
                if mapped is None:
                    unresolved.append({"attempt": source, "url": url, "reason": how})
                    continue
                url = mapped
            test_type = record.get("type", "testharness")
            for sub in record.get("subtests", []):
                name = sub.get("name")
                status = sub.get("status")
                ident = canonical_identity(wpt_sha, test_type, url, name)
                event = {"attempt": source, "status": status, "message": sub.get("message")}
                if ident in conflicts:
                    conflicts[ident]["attempts"].append(event)
                    continue
                if ident in resolved:
                    prev = resolved[ident]
                    if prev["status"] != status:
                        conflicts[ident] = {
                            "identity": ident, "url": url, "type": test_type,
                            "subtest": name, "attempts": prev["attempts"] + [event],
                        }
                        resolved.pop(ident)
                    else:
                        prev["attempts"].append(event)
                    continue
                resolved[ident] = {
                    "identity": ident, "url": url, "type": test_type,
                    "subtest": name, "status": status, "attempts": [event],
                }
    # 同身份同 attempt 重复出现但状态相同的仍记重复证据（dedupe 后可复算）
    for attempt in attempts:
        seen = set()
        for record in attempt.get("cases", []):
            for sub in record.get("subtests", []):
                ident = (normalize_url(record["url"]), sub.get("name"))
                if ident in seen:
                    duplicates.append({"attempt": attempt.get("source", "<attempt>"), "url": ident[0], "subtest": ident[1]})
                seen.add(ident)
    return {
        "resolved": resolved,
        "conflicts": conflicts,
        "unresolved": unresolved,
        "duplicates": duplicates,
        "unique_count": len(resolved) + len(conflicts),
    }


def _binding_equal(a: dict, b: dict, fields=BINDING_SHARED_FIELDS) -> bool:
    return all(str(a.get(f)) == str(b.get(f)) for f in fields)


def aggregate_shards(plan: dict, specs: list[dict], artifacts_dir: Path,
                     wpt_sha: str, expected_binding: dict | None = None,
                     manifest_urls: set[str] | None = None,
                     test_type: str = "testharness") -> dict:
    validate_plan(plan)
    if not _FULL_SHA_RE.fullmatch(wpt_sha or ""):
        raise ToolError("aggregate 需要完整 40 位 WPT SHA")
    if expected_binding is not None:
        validate_binding(expected_binding)
    diagnostics: list[dict] = []
    shard_plan = {s["shard"]: s for s in plan["shards"]}
    by_shard: dict[int, list[dict]] = {}
    for spec in specs:
        shard = spec.get("shard")
        if not isinstance(shard, int) or shard not in shard_plan:
            diagnostics.append({"shard": shard, "reason": "out_of_plan_shard"})
            continue
        by_shard.setdefault(shard, []).append(spec)
    missing_shards = sorted(set(shard_plan) - set(by_shard))
    for shard in missing_shards:
        diagnostics.append({"shard": shard, "reason": "missing_shard", "detail": "无分片产物"})
    attempts: list[dict] = []
    results_by_shard: dict[int, list[str]] = {}
    common_binding = None
    shard_summaries = []
    for shard in sorted(by_shard):
        shard_specs = by_shard[shard]
        if len(shard_specs) > 1:
            diagnostics.append({"shard": shard, "reason": "duplicate_shard",
                                "detail": f"出现 {len(shard_specs)} 份产物"})
            shard_summaries.append({"shard": shard, "status": "duplicate"})
            continue
        spec = shard_specs[0]
        for field in ("status", "started_at", "finished_at", "artifact", "sha256"):
            if not spec.get(field):
                diagnostics.append({"shard": shard, "reason": "invalid_shard_meta",
                                    "detail": f"缺 {field}"})
                break
        else:
            if spec["status"] != "complete":
                diagnostics.append({"shard": shard, "reason": "incomplete_shard",
                                    "detail": str(spec["status"])})
                shard_summaries.append({"shard": shard, "status": spec["status"]})
                continue
            try:
                validate_binding(spec.get("binding"))
            except ToolError as error:
                diagnostics.append({"shard": shard, "reason": "binding_invalid",
                                    "detail": error.message})
                shard_summaries.append({"shard": shard, "status": "binding_invalid"})
                continue
            binding = spec["binding"]
            if expected_binding is not None and not _binding_equal(binding, expected_binding):
                diagnostics.append({"shard": shard, "reason": "binding_mismatch",
                                    "detail": "与预期绑定不一致"})
            if common_binding is None:
                common_binding = binding
            elif not _binding_equal(binding, common_binding):
                diagnostics.append({"shard": shard, "reason": "binding_mismatch",
                                    "detail": "分片间绑定不一致"})
            artifact_path = Path(artifacts_dir) / str(spec["artifact"])
            if not artifact_path.is_file():
                diagnostics.append({"shard": shard, "reason": "missing_artifact",
                                    "detail": str(spec["artifact"])})
                shard_summaries.append({"shard": shard, "status": "missing_artifact"})
                continue
            actual_sha = sha256_file(artifact_path)
            if actual_sha != spec["sha256"]:
                diagnostics.append({"shard": shard, "reason": "artifact_sha_mismatch",
                                    "detail": f"{actual_sha} != {spec['sha256']}"})
                shard_summaries.append({"shard": shard, "status": "sha_mismatch"})
                continue
            try:
                records = load_raw_results(artifact_path, test_type)
            except ToolError as error:
                diagnostics.append({"shard": shard, "reason": error.message.split(":", 1)[0],
                                    "detail": error.message})
                shard_summaries.append({"shard": shard, "status": "invalid_artifact"})
                continue
            planned_ids = set(shard_plan[shard]["case_ids"])
            received: list[str] = []
            seen: set[str] = set()
            for record in records:
                url = normalize_url(record["url"])
                if manifest_urls is not None:
                    mapped, how = map_runner_case(url, manifest_urls)
                    if mapped is None:
                        diagnostics.append({"shard": shard, "reason": how, "detail": url})
                        continue
                    url = mapped
                record["url"] = url
                if url not in planned_ids:
                    diagnostics.append({"shard": shard, "reason": "out_of_plan_case", "detail": url})
                    continue
                if url in seen:
                    diagnostics.append({"shard": shard, "reason": "duplicate_case", "detail": url})
                    continue
                seen.add(url)
                received.append(url)
            missing_cases = sorted(planned_ids - seen)
            for case_id in missing_cases:
                diagnostics.append({"shard": shard, "reason": "missing_case", "detail": case_id})
            results_by_shard[shard] = received
            attempts.append({"source": f"shard-{shard}", "cases": records})
            shard_summaries.append({"shard": shard, "status": "ok", "cases": len(received),
                                    "planned": len(planned_ids)})
    canonical = canonicalize_attempts(attempts, wpt_sha, manifest_urls)
    for ident, conflict in canonical["conflicts"].items():
        diagnostics.append({"shard": None, "reason": "conflict_subtest",
                            "detail": f"{conflict['url']}::{conflict['subtest']} "
                                      f"{[a['status'] for a in conflict['attempts']]}"})
    for item in canonical["unresolved"]:
        diagnostics.append({"shard": None, "reason": item["reason"], "detail": item["url"]})
    for item in canonical["duplicates"]:
        diagnostics.append({"shard": None, "reason": "duplicate_case_dedup",
                            "detail": f"{item['url']}::{item['subtest']}"})
    received_all = sorted({cid for ids in results_by_shard.values() for cid in ids})
    planned_all = sorted(plan["cases"])
    if received_all != planned_all and not any(
        d["reason"] in ("missing_shard", "missing_case", "incomplete_shard",
                        "invalid_artifact", "sha_mismatch", "out_of_plan_case")
        for d in diagnostics
    ):
        diagnostics.append({"shard": None, "reason": "conservation_failed",
                            "detail": f"received {len(received_all)} != planned {len(planned_all)}"})
    status_counts: dict[str, int] = {}
    for item in canonical["resolved"].values():
        status_counts[item["status"]] = status_counts.get(item["status"], 0) + 1
    complete = not diagnostics
    return {
        "schema": AGG_SCHEMA,
        "aggregator_version": AGGREGATOR_VERSION,
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "wpt_revision": wpt_sha,
        "plan_id": plan["plan_id"],
        "total_shards": plan["total_shards"],
        "complete": complete,
        "publishable": complete,
        "missing_shards": missing_shards,
        "diagnostics": diagnostics,
        "counts": {
            "planned_cases": len(planned_all),
            "received_cases": len(received_all),
            "unique_subtest_identities": canonical["unique_count"],
            "resolved_identities": len(canonical["resolved"]),
            "conflict_identities": len(canonical["conflicts"]),
            "unresolved_cases": len(canonical["unresolved"]),
        },
        "status_counts": status_counts,
        "shards": shard_summaries,
        "binding": common_binding,
        "case_ids": received_all,
    }


def cmd_plan(args) -> None:
    if args.manifest and args.cases:
        raise ToolError("--manifest 与 --cases 二选一")
    if args.manifest:
        try:
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        except ImportError:
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        manifest = _load_json_bytes(Path(args.manifest).read_bytes(), args.manifest)
        cases = [c["url"] for c in enumerate_manifest_cases(manifest)
                 if not args.test_type or c["type"] == args.test_type]
    else:
        data = json.loads(Path(args.cases).read_text(encoding="utf-8"))
        cases = data["cases"] if isinstance(data, dict) and "cases" in data else data
    plan = plan_shards(cases, args.total)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(plan, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"分片计划: {args.out} plan_id={plan['plan_id']} cases={plan['case_count']} shards={plan['total_shards']}")


def cmd_aggregate(args) -> None:
    plan = json.loads(Path(args.plan).read_text(encoding="utf-8"))
    artifact_dir = Path(args.artifacts)
    specs = []
    for meta_path in sorted(artifact_dir.glob("*.meta.json")):
        specs.append(json.loads(meta_path.read_text(encoding="utf-8")))
    expected = json.loads(Path(args.expected_binding).read_text(encoding="utf-8")) if args.expected_binding else None
    manifest_urls = None
    if args.manifest:
        try:
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        except ImportError:
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            from wptfyi_aligned import _load_json_bytes, enumerate_manifest_cases
        manifest = _load_json_bytes(Path(args.manifest).read_bytes(), args.manifest)
        manifest_urls = {c["url"] for c in enumerate_manifest_cases(manifest)
                         if not args.test_type or c["type"] == args.test_type}
    result = aggregate_shards(plan, specs, artifact_dir, args.wpt_sha,
                              expected, manifest_urls, args.test_type or "testharness")
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(result, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"聚合: {args.out} complete={result['complete']} missing={result['missing_shards']} "
          f"diagnostics={len(result['diagnostics'])}")
    if not result["complete"]:
        raise SystemExit(2)


def _binding(tmp: Path, job="1"):
    return {
        "source_commit": "1" * 40, "source_tree": "2" * 40,
        "runner_sha256": "3" * 64, "backend": "gpu", "feature": "v8",
        "corpus_revision": "4" * 40, "corpus_digest": "5" * 64,
        "manifest_sha256": "6" * 64, "aggregator_version": AGGREGATOR_VERSION,
        "ci_run_id": "100", "ci_job_id": job, "ci_attempt": "1",
    }


def _write_shard(tmp: Path, shard: int, cases: list[str], binding: dict,
                 result_payload=None) -> dict:
    name = f"shard-{shard}.json"
    payload = result_payload if result_payload is not None else [
        [url, [{"name": "sub", "status": "Pass", "message": None}]] for url in cases
    ]
    path = tmp / name
    if isinstance(payload, bytes):
        path.write_bytes(payload)
    else:
        path.write_text(json.dumps(payload), encoding="utf-8")
    return {
        "shard": shard, "status": "complete",
        "started_at": "2026-12-28T00:00:00Z", "finished_at": "2026-12-28T00:01:00Z",
        "artifact": name, "sha256": sha256_file(path), "binding": binding,
    }


def run_self_test() -> None:
    import tempfile
    sha = "a" * 40
    # 规范身份与变体：query 保留、歧义不折叠、目录前缀按边界
    manifest = {
        "/x/a.any.html", "/x/a.any.worker.html", "/x/b.worker.html",
        "/x/c.html?q=1", "/x/c.html?q=2", "/html/forms/t.html",
    }
    assert map_runner_case("/x/c.html?q=1", manifest) == ("/x/c.html?q=1", "exact")
    assert map_runner_case("/x/c.html?q=3", manifest)[1] == "unresolved_query_variant"
    assert map_runner_case("/x/a.any.js", manifest)[1] == "ambiguous_variant"
    assert map_runner_case("/x/b.worker.js", manifest) == ("/x/b.worker.html", "source_variant")
    assert map_runner_case("/x/a.any.js", {"/x/a.any.worker.html"}) == (
        "/x/a.any.worker.html", "source_variant")
    assert prefix_boundary_match("/html/forms/t.html", "/html/forms")
    assert not prefix_boundary_match("/html/forms-extra/t.html", "/html/forms")
    assert filter_matches_boundary("/html/forms/t.html", "html/forms|dom/")
    assert not filter_matches_boundary("/html/forms-extra/t.html", "html/forms")
    # 普通 query 不合并；重叠数字切片不合并；互斥切片才合并
    summary = {
        "/p.html?a": {"s": "O", "c": [1, 1]},
        "/p.html?b": {"s": "O", "c": [1, 1]},
        "/s.html?1-10": {"s": "O", "c": [5, 10]},
        "/s.html?11-20": {"s": "F", "c": [5, 10]},
        "/o.html?1-10": {"s": "O", "c": [5, 10]},
        "/o.html?5-15": {"s": "O", "c": [5, 10]},
    }
    merged, diags = merge_slice_groups(summary)
    assert "/p.html" not in merged and "?a" not in merged
    assert merged["/s.html"]["total"] == 20 and merged["/s.html"]["passes"] == 10
    assert "/o.html" not in merged and any("重叠" in d for d in diags)
    assert canonical_identity(sha, "testharness", "/x/a.html", "s1") != canonical_identity(
        sha, "testharness", "/x/a.html", "s2")
    assert canonical_identity(sha, "testharness", "/x/a.html?s=1") != canonical_identity(
        sha, "testharness", "/x/a.html?s=2")

    # attempts：同状态去重、冲突不择优、保留尝试历史
    attempts = [
        {"source": "a", "cases": [{"url": "/x/c.html?q=1", "type": "testharness",
                                   "subtests": [{"name": "s", "status": "Pass"}]}]},
        {"source": "b", "cases": [{"url": "/x/c.html?q=1", "type": "testharness",
                                   "subtests": [{"name": "s", "status": "Pass"}]}]},
    ]
    canon = canonicalize_attempts(attempts, sha)
    assert canon["unique_count"] == 1 and not canon["conflicts"]
    assert len(next(iter(canon["resolved"].values()))["attempts"]) == 2
    attempts[1]["cases"][0]["subtests"][0]["status"] = "Fail"
    canon = canonicalize_attempts(attempts, sha)
    assert canon["unique_count"] == 1 and not canon["resolved"] and len(canon["conflicts"]) == 1
    assert len(next(iter(canon["conflicts"].values()))["attempts"]) == 2

    # 分片计划守恒与篡改检测
    cases = [f"/x/case-{i}.html" for i in range(24)]
    plan = plan_shards(cases, 6)
    validate_plan(plan)
    assert {c for s in plan["shards"] for c in s["case_ids"]} == set(cases)
    assert sum(s["case_count"] for s in plan["shards"]) == len(cases)
    assert plan_shards(cases, 6)["plan_id"] == plan["plan_id"]
    tampered = json.loads(json.dumps(plan))
    tampered["shards"][0]["case_ids"].append(tampered["shards"][1]["case_ids"][0])
    tampered["shards"][0]["case_count"] += 1
    try:
        validate_plan(tampered)
        raise AssertionError("篡改分片未被拒绝")
    except ToolError:
        pass

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        binding = _binding(root)
        specs = []
        for shard in plan["shards"]:
            specs.append(_write_shard(root, shard["shard"], shard["case_ids"], binding))
        result = aggregate_shards(plan, specs, root, sha, binding)
        assert result["complete"] and result["publishable"]
        assert result["counts"]["planned_cases"] == 24
        assert result["counts"]["resolved_identities"] == 24
        assert result["status_counts"] == {"Pass": 24}
        # 缺片：产生诊断快照、不得发布为完整
        res = aggregate_shards(plan, [s for s in specs if s["shard"] != 2], root, sha, binding)
        assert not res["complete"] and not res["publishable"]
        assert res["missing_shards"] == [2]
        assert any(d["reason"] == "missing_shard" for d in res["diagnostics"])
        # 重复分片
        res = aggregate_shards(plan, specs + [dict(specs[0])], root, sha, binding)
        assert not res["complete"] and any(d["reason"] == "duplicate_shard" for d in res["diagnostics"])
        # 空/截断 JSON、摘要不符
        s0 = plan["shards"][0]
        for payload, reason in ((b"", "empty_artifact"), (b"[{\"bad\":", "invalid_json")):
            bad = _write_shard(root, s0["shard"], s0["case_ids"], binding, payload)
            res = aggregate_shards(plan, [bad] + specs[1:], root, sha, binding)
            assert not res["complete"] and any(d["reason"] == reason for d in res["diagnostics"]), res
        bad = dict(specs[0]); bad["sha256"] = "0" * 64
        res = aggregate_shards(plan, [bad] + specs[1:], root, sha, binding)
        assert any(d["reason"] == "artifact_sha_mismatch" for d in res["diagnostics"])
        # 计划外 case 与缺 case
        other = [c for s in plan["shards"][1:] for c in s["case_ids"]][0]
        bad = _write_shard(root, s0["shard"], s0["case_ids"] + [other], binding)
        res = aggregate_shards(plan, [bad] + specs[1:], root, sha, binding)
        assert any(d["reason"] == "out_of_plan_case" for d in res["diagnostics"])
        bad = _write_shard(root, s0["shard"], s0["case_ids"][1:], binding)
        res = aggregate_shards(plan, [bad] + specs[1:], root, sha, binding)
        assert any(d["reason"] == "missing_case" for d in res["diagnostics"])
        # 绑定不一致（源码/runner 或预期绑定）
        other_binding = _binding(root); other_binding["runner_sha256"] = "7" * 64
        bad = _write_shard(root, s0["shard"], s0["case_ids"], other_binding)
        res = aggregate_shards(plan, [bad] + specs[1:], root, sha, binding)
        assert any(d["reason"] == "binding_mismatch" for d in res["diagnostics"])
        # 子测冲突（重复 case 不重复入账，但 canonicalize 冲突优先）
        c_attempts = [
            {"source": "a", "cases": [{"url": "/x/y.html", "type": "testharness",
                                       "subtests": [{"name": "s", "status": "Pass"}]}]},
            {"source": "b", "cases": [{"url": "/x/y.html", "type": "testharness",
                                       "subtests": [{"name": "s", "status": "Timeout"}]}]},
        ]
        c = canonicalize_attempts(c_attempts, sha)
        assert len(c["conflicts"]) == 1 and not c["resolved"]
    print("wptfyi_integrity self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--cases")
    p.add_argument("--manifest")
    p.add_argument("--test-type")
    p.add_argument("--total", type=int, required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_plan)
    p = sub.add_parser("aggregate")
    p.add_argument("--plan", required=True)
    p.add_argument("--artifacts", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--wpt-sha", required=True)
    p.add_argument("--manifest")
    p.add_argument("--test-type")
    p.add_argument("--expected-binding")
    p.set_defaults(func=cmd_aggregate)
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
