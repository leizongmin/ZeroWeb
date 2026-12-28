#!/usr/bin/env python3
"""WPT 同版本对账基础设施（M0/M1）：版本锁、manifest 枚举与语料完整性。"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent.parent.parent
DEFAULT_CACHE = REPO_ROOT / "tests/wpt-runner" / "wptfyi-cache"
DEFAULT_LOCK = REPO_ROOT / "tests/wpt-runner" / "wptfyi-aligned" / "lock.json"
ALIGNED_PRODUCTS = ("chrome", "firefox", "safari")
LOCK_SCHEMA = "zeroweb-wpt-aligned-lock/v1"
CORPUS_SCHEMA = "zeroweb-wpt-corpus-lock/v1"
IMPORTER_VERSION = "zeroweb-wpt-import/v1"
API_RUNS_ENDPOINT = "https://wpt.fyi/api/runs"
_FULL_SHA_RE = re.compile(r"^[0-9a-f]{40}$")
_URL_SHA_RE = re.compile(r"/([0-9a-f]{40})/")


class ToolError(SystemExit):
    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


def sha256_bytes(payload: bytes) -> str:
    return hashlib.sha256(payload).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def normalize_test_url(path: str) -> str:
    return path if path.startswith("/") else "/" + path


def resolve_full_revision(run: dict) -> str:
    """取完整 40 位 SHA；截断 revision 只能作为前缀校验，不能当锁值。"""
    candidates: set[str] = set()
    full = run.get("full_revision_hash")
    if isinstance(full, str) and full:
        candidates.add(full)
    revision = run.get("revision")
    if isinstance(revision, str) and _FULL_SHA_RE.fullmatch(revision):
        candidates.add(revision)
    for key in ("results_url", "raw_results_url"):
        value = run.get(key)
        if isinstance(value, str):
            match = _URL_SHA_RE.search(value)
            if match:
                candidates.add(match.group(1))
    if not candidates:
        raise ToolError(f"{run.get('browser_name')} run 缺完整 40 位 WPT SHA")
    if len(candidates) != 1:
        raise ToolError(f"{run.get('browser_name')} run SHA 字段不一致: {sorted(candidates)}")
    sha = next(iter(candidates))
    if not _FULL_SHA_RE.fullmatch(sha):
        raise ToolError(f"WPT SHA 非 40 位小写十六进制: {sha!r}")
    if isinstance(revision, str) and revision and not sha.startswith(revision):
        raise ToolError(f"截断 revision {revision!r} 与完整 SHA {sha} 不匹配")
    return sha


_SCRIPT_PIN_RE = re.compile(
    r'^[ \t]*(WPT_REV|DP_POSTPIN_REV|PIN_DRIFT_REV)="([0-9a-f]{40})"[ \t]*$', re.M
)


def collect_script_pins(scripts_dir: Path = SCRIPTS_DIR) -> list[dict]:
    pins = []
    for script in sorted(Path(scripts_dir).rglob("*.sh")):
        rel = script.relative_to(scripts_dir).as_posix()
        text = script.read_text(encoding="utf-8", errors="replace")
        for match in _SCRIPT_PIN_RE.finditer(text):
            pins.append({"script": rel, "variable": match.group(1), "revision": match.group(2)})
    return pins


def audit_script_pins(pins: list[dict], expected_revision: str) -> dict:
    if not _FULL_SHA_RE.fullmatch(expected_revision or ""):
        raise ToolError(f"期望 revision 非法: {expected_revision!r}")
    if not pins:
        raise ToolError("未扫描到任何 WPT_REV/DP_POSTPIN_REV/PIN_DRIFT_REV pin")
    counts: dict[str, int] = {}
    mismatched = []
    for pin in pins:
        rev = pin["revision"]
        if not _FULL_SHA_RE.fullmatch(rev):
            raise ToolError(f"{pin['script']} 存在非完整 SHA pin: {rev!r}")
        counts[rev] = counts.get(rev, 0) + 1
        if rev != expected_revision:
            mismatched.append(pin)
    if mismatched:
        sample = ", ".join(f"{m['script']}:{m['variable']}" for m in mismatched[:5])
        raise ToolError(f"存在 {len(mismatched)} 个非目标 WPT pin（期望 {expected_revision}）: {sample}")
    return {"expected_revision": expected_revision, "pin_count": len(pins),
            "script_count": len({p["script"] for p in pins}), "counts": counts}


def cmd_audit_pins(args) -> None:
    try:
        lock = json.loads(Path(args.lock).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取版本锁失败: {error}") from error
    expected = validate_lock(lock)
    result = audit_script_pins(collect_script_pins(Path(args.scripts_dir) if args.scripts_dir else SCRIPTS_DIR), expected)
    print(f"WPT pin 审计: {result['script_count']} 脚本 / {result['pin_count']} 处 pin 全部 @ {expected}")


def build_lock(runs: list[dict], cache: Path, products=ALIGNED_PRODUCTS) -> dict:
    products = list(products)
    if len(runs) != len(products) or {r.get("browser_name") for r in runs} != set(products):
        raise ToolError(f"aligned run 产品集不符: {[r.get('browser_name') for r in runs]}")
    shas = {resolve_full_revision(r) for r in runs}
    if len(shas) != 1:
        raise ToolError(f"aligned run revision 不一致: {sorted(shas)}")
    wpt_revision = next(iter(shas))
    browsers = {}
    for run in sorted(runs, key=lambda r: r["browser_name"]):
        name = run["browser_name"]
        run_id = run.get("id")
        for field in ("browser_version", "created_at", "results_url", "raw_results_url"):
            if not run.get(field):
                raise ToolError(f"{name} run 缺字段 {field}")
        if run_id is None or isinstance(run_id, bool) or str(run_id).strip() == "":
            raise ToolError(f"{name} run 缺 id")
        summary_path = cache / f"summary-{name}.json"
        if not summary_path.is_file():
            raise ToolError(f"缺 {summary_path}；先运行 wptfyi_gap.py fetch")
        raw = summary_path.read_bytes()
        try:
            summary = json.loads(raw.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            raise ToolError(f"{summary_path} 不是合法 JSON: {error}") from error
        if not isinstance(summary, dict) or not summary:
            raise ToolError(f"{summary_path} 为空或非法 summary")
        browsers[name] = {
            "run_id": run_id,
            "browser_version": run["browser_version"],
            "os": {"name": run.get("os_name"), "version": run.get("os_version")},
            "created_at": run["created_at"],
            "results_url": run["results_url"],
            "raw_results_url": run["raw_results_url"],
            "summary_file": summary_path.name,
            "summary_sha256": sha256_bytes(raw),
            "summary_bytes": len(raw),
            "summary_entries": len(summary),
            "labels": list(run.get("labels") or []),
        }
    return {
        "schema": LOCK_SCHEMA,
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "wpt_revision": wpt_revision,
        "source": {
            "endpoint": API_RUNS_ENDPOINT,
            "products": products,
            "labels": "stable",
            "aligned": True,
        },
        "browsers": browsers,
    }


def validate_lock(lock: dict, cache: Path | None = None) -> str:
    if not isinstance(lock, dict) or lock.get("schema") != LOCK_SCHEMA:
        raise ToolError(f"版本锁 schema 非 {LOCK_SCHEMA}")
    sha = lock.get("wpt_revision")
    if not isinstance(sha, str) or not _FULL_SHA_RE.fullmatch(sha):
        raise ToolError(f"版本锁缺完整 40 位 WPT SHA: {sha!r}")
    browsers = lock.get("browsers")
    if not isinstance(browsers, dict) or set(browsers) != set(ALIGNED_PRODUCTS):
        raise ToolError(f"版本锁浏览器集合不符: {sorted(browsers or {})}")
    for name, entry in browsers.items():
        if not isinstance(entry, dict):
            raise ToolError(f"{name} 锁条目非法")
        for field in ("run_id", "browser_version", "created_at", "results_url",
                      "raw_results_url", "summary_file", "summary_sha256"):
            if entry.get(field) in (None, ""):
                raise ToolError(f"{name} 锁缺字段 {field}")
        if not re.fullmatch(r"[0-9a-f]{64}", str(entry["summary_sha256"])):
            raise ToolError(f"{name} summary_sha256 非法")
        if field := entry.get("raw_results_url"):
            if not isinstance(field, str) or not field.startswith(("http://", "https://")):
                raise ToolError(f"{name} raw_results_url 非 URL")
        if cache is not None:
            path = Path(cache) / str(entry["summary_file"])
            if not path.is_file():
                raise ToolError(f"缺缓存文件 {path}")
            actual = sha256_file(path)
            if actual != entry["summary_sha256"]:
                raise ToolError(f"{name} summary 摘要漂移: {actual} != {entry['summary_sha256']}")
    return sha


def _load_json_bytes(raw: bytes, source: str):
    if raw[:2] == b"\x1f\x8b":
        try:
            raw = gzip.decompress(raw)
        except (OSError, EOFError) as error:
            raise ToolError(f"{source} gzip 解码失败: {error}") from error
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ToolError(f"{source} 不是合法 JSON: {error}") from error


def _normalize_references(raw) -> list[dict]:
    refs = []
    for item in raw or []:
        if isinstance(item, str):
            refs.append({"url": normalize_test_url(item), "relation": None})
        elif isinstance(item, (list, tuple)) and item and isinstance(item[0], str):
            relation = item[1] if len(item) > 1 and isinstance(item[1], str) else None
            refs.append({"url": normalize_test_url(item[0]), "relation": relation})
        elif isinstance(item, dict) and isinstance(item.get("url"), str):
            rel = item.get("relation", item.get("type"))
            refs.append({"url": normalize_test_url(item["url"]),
                         "relation": rel if isinstance(rel, str) else None})
        else:
            raise ToolError(f"manifest reference 形状非法: {item!r}")
    return refs


def enumerate_manifest_cases(manifest) -> list[dict]:
    """从上游 manifest 枚举精确 test URL；保留 query、source 与参考关系。"""
    raw_items: list[tuple[str, str, dict]] = []
    if isinstance(manifest, dict) and isinstance(manifest.get("items"), dict):
        groups = manifest["items"]
    elif isinstance(manifest, dict):
        groups = {k: v for k, v in manifest.items()
                  if k in ("testharness", "reftest", "manual", "crashtest", "wdspec", "support")}
    elif isinstance(manifest, list):
        for item in manifest:
            if not isinstance(item, dict):
                raise ToolError(f"manifest 条目非法: {item!r}")
            test_type = item.get("type") or item.get("test_type")
            url = item.get("test") or item.get("path")
            if not isinstance(test_type, str) or not isinstance(url, str):
                raise ToolError(f"manifest 条目缺 type/test: {item!r}")
            raw_items.append((test_type, url, item))
        groups = {}
    else:
        raise ToolError("manifest 顶层须为 JSON 对象或数组")
    if isinstance(groups, dict):
        for test_type, entries in groups.items():
            if not isinstance(test_type, str) or not isinstance(entries, dict):
                raise ToolError(f"manifest 分组 {test_type!r} 形状非法")
            for url, meta in entries.items():
                if not isinstance(url, str):
                    raise ToolError(f"manifest 路径非字符串: {url!r}")
                raw_items.append((test_type, url, meta if isinstance(meta, dict) else {}))
    cases, seen = [], set()
    for test_type, url, meta in raw_items:
        if test_type == "support":
            continue
        normalized = normalize_test_url(url)
        if ".." in normalized.split("?", 1)[0].split("/"):
            raise ToolError(f"manifest 路径含 ..: {url!r}")
        key = (test_type, normalized)
        if key in seen:
            raise ToolError(f"manifest 存在重复精确用例: {key}")
        seen.add(key)
        source = meta.get("source")
        cases.append({
            "url": normalized,
            "type": test_type,
            "source": normalize_test_url(source) if isinstance(source, str) and source else None,
            "references": _normalize_references(meta.get("references")),
            "fuzzy": meta.get("fuzzy", meta.get("fuzzy_metadata")),
            "timeout": meta.get("timeout"),
            "testdriver": bool(meta.get("testdriver", False)),
            "title": meta.get("title"),
        })
    if not cases:
        raise ToolError("manifest 未枚举到任何测试用例")
    cases.sort(key=lambda c: (c["type"], c["url"]))
    return cases


def _corpus_rel_path(url: str, source: str) -> str:
    path = url.split("?", 1)[0].split("#", 1)[0]
    if path.startswith("/"):
        path = path[1:]
    if not path or path.startswith("/") or ".." in path.split("/"):
        raise ToolError(f"{source} 路径非法: {url!r}")
    return path


def build_corpus_lock(root: Path, revision: str, manifest_path: Path,
                      import_rules=None, local_patches=None, dependencies=None) -> dict:
    if not _FULL_SHA_RE.fullmatch(revision or ""):
        raise ToolError(f"语料锁需要完整 40 位 WPT SHA: {revision!r}")
    root = Path(root)
    if not root.is_dir():
        raise ToolError(f"语料目录不存在: {root}")
    manifest_bytes = Path(manifest_path).read_bytes()
    manifest = _load_json_bytes(manifest_bytes, str(manifest_path))
    cases = enumerate_manifest_cases(manifest)
    files = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        rel = path.relative_to(root).as_posix()
        files[rel] = {"sha256": sha256_file(path), "bytes": path.stat().st_size}
    if not files:
        raise ToolError(f"语料目录为空，不能视为缓存命中: {root}")
    required: dict[str, str] = {}
    for case in cases:
        required[_corpus_rel_path(case["url"], "test")] = f"test {case['url']}"
        if case["source"]:
            required[_corpus_rel_path(case["source"], "source")] = f"source of {case['url']}"
        for ref in case["references"]:
            required[_corpus_rel_path(ref["url"], "reference")] = f"reference of {case['url']}"
    for dep in dependencies or []:
        if not isinstance(dep, str) or not dep:
            raise ToolError(f"依赖项非法: {dep!r}")
        required[_corpus_rel_path(dep, "dependency")] = "explicit dependency"
    missing = sorted(rel for rel in required if rel not in files)
    if missing:
        raise ToolError(f"语料缺文件/依赖: {missing[:8]}{' ...' if len(missing) > 8 else ''}")
    if not isinstance(import_rules, list) or not all(
        isinstance(rule, (str, dict)) for rule in import_rules
    ):
        raise ToolError("import_rules 须为字符串或对象列表")
    if local_patches is None:
        local_patches = []
    if not isinstance(local_patches, list):
        raise ToolError("local_patches 须为列表")
    payload = {
        "revision": revision,
        "manifest_sha256": sha256_bytes(manifest_bytes),
        "manifest_cases": len(cases),
        "importer_version": IMPORTER_VERSION,
        "import_rules": sorted(import_rules, key=lambda x: json.dumps(x, sort_keys=True)),
        "local_patches": sorted(local_patches, key=lambda x: json.dumps(x, sort_keys=True)),
        "files": files,
        "required": sorted(required),
        "cases": cases,
    }
    digest = sha256_bytes(json.dumps(payload, sort_keys=True, separators=(",", ":")).encode())
    return {
        "schema": CORPUS_SCHEMA,
        **payload,
        "corpus_digest": digest,
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
    }


def verify_corpus_lock(lock: dict, root: Path, expected_revision: str | None = None,
                       expected_manifest: Path | None = None) -> str:
    if not isinstance(lock, dict) or lock.get("schema") != CORPUS_SCHEMA:
        raise ToolError(f"语料锁 schema 非 {CORPUS_SCHEMA}")
    revision = lock.get("revision")
    if not isinstance(revision, str) or not _FULL_SHA_RE.fullmatch(revision):
        raise ToolError(f"语料锁缺完整 40 位 WPT SHA: {revision!r}")
    if expected_revision is not None and revision != expected_revision:
        raise ToolError(f"语料 pin 不符: 锁 {revision} != 期望 {expected_revision}")
    manifest_sha = lock.get("manifest_sha256")
    if not isinstance(manifest_sha, str) or not re.fullmatch(r"[0-9a-f]{64}", manifest_sha):
        raise ToolError("语料锁 manifest_sha256 非法")
    if expected_manifest is not None:
        actual_manifest = sha256_file(Path(expected_manifest))
        if actual_manifest != manifest_sha:
            raise ToolError("语料锁 manifest 摘要漂移（错 pin 或换 manifest）")
    root = Path(root)
    if not root.is_dir():
        raise ToolError(f"语料目录不存在: {root}")
    locked = lock.get("files")
    if not isinstance(locked, dict) or not locked:
        raise ToolError("语料锁 files 为空")
    actual_files = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        rel = path.relative_to(root).as_posix()
        actual_files[rel] = {"sha256": sha256_file(path), "bytes": path.stat().st_size}
    missing = sorted(set(locked) - set(actual_files))
    extra = sorted(set(actual_files) - set(locked))
    changed = sorted(k for k in set(locked) & set(actual_files) if locked[k] != actual_files[k])
    if missing or extra or changed:
        raise ToolError(f"语料完整性失败：缺 {missing[:5]} 多 {extra[:5]} 变更 {changed[:5]}")
    payload = {k: lock[k] for k in (
        "revision", "manifest_sha256", "manifest_cases", "importer_version",
        "import_rules", "local_patches", "files", "required", "cases",
    )}
    digest = sha256_bytes(json.dumps(payload, sort_keys=True, separators=(",", ":")).encode())
    if digest != lock.get("corpus_digest"):
        raise ToolError("语料锁 corpus_digest 校验失败")
    return revision


def _write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    tmp.replace(path)


def cmd_lock(args) -> None:
    cache = Path(args.cache)
    try:
        runs = json.loads((cache / "runs.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取 runs 缓存失败 {cache / 'runs.json'}: {error}") from error
    if not isinstance(runs, list):
        raise ToolError("runs.json 顶层须为数组")
    lock = build_lock(runs, cache, args.products.split(","))
    _write_json(Path(args.out), lock)
    print(f"版本锁: {args.out} @ {lock['wpt_revision']}")


def cmd_verify_lock(args) -> None:
    try:
        lock = json.loads(Path(args.lock).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取版本锁失败 {args.lock}: {error}") from error
    sha = validate_lock(lock, Path(args.cache) if args.cache else None)
    print(f"版本锁有效 @ {sha}")


def cmd_corpus_lock(args) -> None:
    lock = build_corpus_lock(
        Path(args.root), args.revision, Path(args.manifest),
        import_rules=list(args.import_rule or []),
        local_patches=list(args.local_patch or []),
        dependencies=list(args.dependency or []),
    )
    _write_json(Path(args.out), lock)
    print(f"语料锁: {args.out} digest={lock['corpus_digest']} files={len(lock['files'])}")


def cmd_corpus_verify(args) -> None:
    try:
        lock = json.loads(Path(args.lock).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取语料锁失败 {args.lock}: {error}") from error
    rev = verify_corpus_lock(
        lock, Path(args.root),
        expected_revision=args.expected_revision,
        expected_manifest=Path(args.expected_manifest) if args.expected_manifest else None,
    )
    print(f"语料锁有效 @ {rev} files={len(lock['files'])}")


def check_lock_drift(lock: dict, cache: Path) -> dict:
    validate_lock(lock)
    try:
        runs = json.loads((Path(cache) / "runs.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取 runs 缓存失败: {error}") from error
    current = build_lock(runs, Path(cache))
    locked_rev = lock["wpt_revision"]
    current_rev = current["wpt_revision"]
    changed = []
    for product in ALIGNED_PRODUCTS:
        old = lock["browsers"][product]
        new = current["browsers"][product]
        if old["run_id"] != new["run_id"] or old["summary_sha256"] != new["summary_sha256"] or old["browser_version"] != new["browser_version"]:
            changed.append(product)
    return {
        "same_revision": locked_rev == current_rev,
        "same_lock": locked_rev == current_rev and not changed,
        "locked_revision": locked_rev,
        "current_revision": current_rev,
        "changed_browsers": changed,
        "current_lock": current,
    }


def cmd_drift_check(args) -> None:
    try:
        lock = json.loads(Path(args.lock).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取版本锁失败: {error}") from error
    report = check_lock_drift(lock, Path(args.cache))
    if args.out:
        _write_json(Path(args.out), report)
    print(f"版本锁漂移检查: locked={report['locked_revision']} current={report['current_revision']} "
          f"changed={report['changed_browsers']}")
    if args.strict and not report["same_lock"]:
        raise SystemExit(2)


def cmd_manifest_cases(args) -> None:
    manifest = _load_json_bytes(Path(args.manifest).read_bytes(), args.manifest)
    cases = enumerate_manifest_cases(manifest)
    _write_json(Path(args.out), {"cases": cases})
    print(f"manifest 用例: {len(cases)} → {args.out}")


def run_self_test() -> None:
    import tempfile
    sha = "a" * 40
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        cache = root / "cache"
        cache.mkdir()
        runs = []
        for product in ALIGNED_PRODUCTS:
            (cache / f"summary-{product}.json").write_text(json.dumps({"/a.html": {"s": "O", "c": [1, 1]}}))
            runs.append({
                "id": abs(hash(product)) % 100000,
                "browser_name": product, "browser_version": "1.0",
                "os_name": "linux", "os_version": "22.04", "revision": sha[:10],
                "full_revision_hash": sha,
                "created_at": "2026-12-28T00:00:00Z",
                "results_url": f"https://storage.example/{sha}/{product}.json.gz",
                "raw_results_url": f"https://storage.example/raw/{sha}/{product}/report.json",
            })
        (cache / "runs.json").write_text(json.dumps(runs), encoding="utf-8")
        lock = build_lock(runs, cache)
        assert lock["wpt_revision"] == sha
        assert validate_lock(lock, cache) == sha
        assert check_lock_drift(lock, cache)["same_lock"] is True
        # 截断 SHA 不能单独成锁；错 SHA 拒绝；summary 漂移拒绝
        bad = [dict(r) for r in runs]
        bad[0].pop("full_revision_hash"); bad[0].pop("raw_results_url")
        bad[0]["results_url"] = "https://x/" + sha[:10] + "/a"
        try:
            build_lock(bad, cache)
            raise AssertionError("截断 SHA 未被拒绝")
        except ToolError:
            pass
        bad = [dict(r) for r in runs]; bad[0]["full_revision_hash"] = "b" * 40
        try:
            build_lock(bad, cache)
            raise AssertionError("不一致 SHA 未被拒绝")
        except ToolError:
            pass
        (cache / "summary-chrome.json").write_text("{}")
        try:
            validate_lock(lock, cache)
            raise AssertionError("summary 漂移未被拒绝")
        except ToolError:
            pass

        pins_dir = root / "pins"
        pins_dir.mkdir()
        (pins_dir / "a.sh").write_text(f'WPT_REV="{sha}"\n')
        assert audit_script_pins(collect_script_pins(pins_dir), sha)["pin_count"] == 1
        (pins_dir / "b.sh").write_text('WPT_REV="' + "b" * 40 + '"\n')
        try:
            audit_script_pins(collect_script_pins(pins_dir), sha)
            raise AssertionError("错 pin 未被拒绝")
        except ToolError:
            pass
        (pins_dir / "b.sh").unlink()

        # manifest：精确 URL/query/参考关系；缺失参考页、缺 IDL、错 pin/额外文件拒绝
        corpus = root / "corpus"
        (corpus / "x").mkdir(parents=True)
        (corpus / "x" / "t.html").write_text("<link rel=stylesheet href=r.css>")
        (corpus / "x" / "t-any.any.html").write_text("window")
        (corpus / "x" / "t-any.any.worker.html").write_text("worker")
        (corpus / "x" / "t-det.worker.html").write_text("det")
        (corpus / "x" / "t-det.worker.js").write_text("det-js")
        (corpus / "x" / "t-any.any.js").write_text("any-js")
        (corpus / "x" / "r.css").write_text("body{}")
        (corpus / "x" / "t-ref.html").write_text("ref")
        (corpus / "x" / "api.idl").write_text("interface X {};")
        manifest = {
            "version": 8,
            "items": {
                "testharness": {
                    "/x/t.html?q=1": {"source": "/x/t.html", "testdriver": True},
                    "/x/t-any.any.html": {"source": "/x/t-any.any.js"},
                    "/x/t-any.any.worker.html": {"source": "/x/t-any.any.js"},
                    "/x/t-det.worker.html": {"source": "/x/t-det.worker.js"},
                },
                "reftest": {
                    "/x/t-ref.html": {"references": [["/x/t-ref.html", "=="], ["/x/t.txt", "!="]]},
                },
            },
        }
        # 缺参考文件应先拒绝
        mpath = root / "manifest.json"
        mpath.write_text(json.dumps(manifest))
        try:
            build_corpus_lock(corpus, sha, mpath, dependencies=["/x/api.idl"])
            raise AssertionError("缺参考页未被拒绝")
        except ToolError:
            pass
        (corpus / "x" / "t.txt").write_text("other")
        cases = enumerate_manifest_cases(manifest)
        urls = [c["url"] for c in cases]
        assert "/x/t.html?q=1" in urls and "/x/t-any.any.html" in urls and "/x/t-any.any.worker.html" in urls
        ref = next(c for c in cases if c["url"] == "/x/t-ref.html")
        assert {r["relation"] for r in ref["references"]} == {"==", "!="}
        cl1 = build_corpus_lock(corpus, sha, mpath, import_rules=["copy"], dependencies=["/x/api.idl"])
        cl2 = build_corpus_lock(corpus, sha, mpath, import_rules=["copy"], dependencies=["/x/api.idl"])
        assert cl1["corpus_digest"] == cl2["corpus_digest"]  # 冷/热摘要一致
        assert verify_corpus_lock(cl1, corpus, sha, mpath) == sha
        try:
            verify_corpus_lock(cl1, corpus, "b" * 40)
            raise AssertionError("错 pin 未被拒绝")
        except ToolError:
            pass
        (corpus / "x" / "api.idl").unlink()
        try:
            verify_corpus_lock(cl1, corpus, sha)
            raise AssertionError("删 IDL 未被拒绝")
        except ToolError:
            pass
        (corpus / "x" / "api.idl").write_text("interface X {};")
        cl3 = build_corpus_lock(corpus, sha, mpath, import_rules=["copy"], dependencies=["/x/api.idl"])
        assert cl3["corpus_digest"] == cl1["corpus_digest"]
        (corpus / "x" / "extra.txt").write_text("drift")
        try:
            verify_corpus_lock(cl1, corpus, sha)
            raise AssertionError("额外漂移文件未被拒绝")
        except ToolError:
            pass
        (corpus / "x" / "extra.txt").unlink()
        empty = root / "empty"
        empty.mkdir()
        try:
            build_corpus_lock(empty, sha, mpath)
            raise AssertionError("空目录未被拒绝")
        except ToolError:
            pass
    print("wptfyi_aligned self-test: 全部通过")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("lock")
    p.add_argument("--cache", default=str(DEFAULT_CACHE))
    p.add_argument("--out", default=str(DEFAULT_LOCK))
    p.add_argument("--products", default=",".join(ALIGNED_PRODUCTS))
    p.set_defaults(func=cmd_lock)
    p = sub.add_parser("verify-lock")
    p.add_argument("--lock", default=str(DEFAULT_LOCK))
    p.add_argument("--cache", default="")
    p.set_defaults(func=cmd_verify_lock)
    p = sub.add_parser("corpus-lock")
    p.add_argument("--root", required=True)
    p.add_argument("--revision", required=True)
    p.add_argument("--manifest", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--import-rule", action="append")
    p.add_argument("--local-patch", action="append")
    p.add_argument("--dependency", action="append")
    p.set_defaults(func=cmd_corpus_lock)
    p = sub.add_parser("corpus-verify")
    p.add_argument("--root", required=True)
    p.add_argument("--lock", required=True)
    p.add_argument("--expected-revision")
    p.add_argument("--expected-manifest")
    p.set_defaults(func=cmd_corpus_verify)
    p = sub.add_parser("audit-pins")
    p.add_argument("--lock", default=str(DEFAULT_LOCK))
    p.add_argument("--scripts-dir", default="")
    p.set_defaults(func=cmd_audit_pins)
    p = sub.add_parser("drift-check")
    p.add_argument("--lock", default=str(DEFAULT_LOCK))
    p.add_argument("--cache", default=str(DEFAULT_CACHE))
    p.add_argument("--out", default="")
    p.add_argument("--strict", action="store_true")
    p.set_defaults(func=cmd_drift_check)
    p = sub.add_parser("manifest-cases")
    p.add_argument("--manifest", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_manifest_cases)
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
