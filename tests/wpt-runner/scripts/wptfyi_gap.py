#!/usr/bin/env python3
"""wpt.fyi 差距分析工具（阶段 0：语料 revision 台账；阶段 1：三浏览器交集差距清单）。

只读接入 wpt.fyi 公开数据：拉取 chrome/firefox/safari aligned stable run 的
summary_v2 汇总，与 zero-wpt-runner `--json` 输出按测试路径交集对比，产出：

- gap_core    —— 三家浏览器全过、ZeroWeb 未全过的文件（最高价值修复清单）
- gap_partial —— 至少一家全过、ZeroWeb 未全过
- both_fail   —— 交集内没有任何一方全过（上游测试脆/规范歧义/三家均未执行，
  降优先级）
- zw_strong   —— ZeroWeb 全过、至少一家浏览器未全过（信息面）
- both_pass   —— 双方都全过
- zw_env_limited —— ZeroWeb 侧未全过、且失败子测试信息全部命中环境受限标记
  （如 `zw-static-corpus`：静态语料无法执行的服务端行为），是语料边界而非
  引擎差距，单列不计入 gap。

口径与限制见 docs/compat/wptfyi-gap-analysis.md；子命令：

  revisions   打印语料 fetch 脚本的 WPT_REV pin 台账（无网络）
  fetch       下载/刷新三浏览器 aligned stable summary 到缓存目录
  gap         差距分析（读缓存 + ZeroWeb 结果目录，写 markdown/json 报告）
  coverage    全量对账：ZW 实跑结果对照三家并集全量清单，未覆盖记 0——
              产出全量 WPT 子测试通过率与分目录缺口地图（指导扩覆盖排期）
  self-test   离线自测（合成数据，不联网）

网络走 urllib，遵循 HTTPS_PROXY/HTTP_PROXY 环境变量（本机代理脚本
~/use-proxy-local.sh 导出后再运行）。全部逻辑只用标准库。
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
import tempfile
import urllib.request
from collections import defaultdict

try:
    from wptfyi_aligned import build_lock as _build_aligned_lock, resolve_full_revision
    from wptfyi_integrity import merge_slice_groups, runner_result_files
    from wptfyi_strict import (
        load_browser_raw, load_wptfyi_report, load_zw_subtests, strict_subtest_metrics,
    )
except ImportError:  # 从其他 cwd 以模块方式加载时的兜底
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from wptfyi_aligned import build_lock as _build_aligned_lock, resolve_full_revision
    from wptfyi_integrity import merge_slice_groups, runner_result_files
    from wptfyi_strict import (
        load_browser_raw, load_wptfyi_report, load_zw_subtests, strict_subtest_metrics,
    )
from datetime import datetime, timezone
from pathlib import Path

API_RUNS_URL = "https://wpt.fyi/api/runs"
DEFAULT_PRODUCTS = ["chrome", "firefox", "safari"]

# 对照产品：进 coverage 的 browser_totals 对照表，不进分母——ladybird 只有
# master/experimental nightly run（无 stable 频道），revision 不与三家对齐，
# 塞进并集会把不同代上游测试面混进口径。值为该产品在 wpt.fyi 的 run 频道。
COMPARE_PRODUCTS = {"ladybird": "experimental"}
DEFAULT_TIMEOUT = 120
DOWNLOAD_RETRIES = 3

# 仓库锚定路径（本文件位于 <repo>/tests/wpt-runner/scripts/ 下）；
# 默认缓存目录不依赖进程 cwd，避免从子目录调用时写错位置、绕过 gitignore。
SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent.parent.parent
DEFAULT_CACHE = REPO_ROOT / "tests/wpt-runner" / "wptfyi-cache"

# summary_v2 的 s 字段是单字符/短码状态（wpt.fyi 内部编码）：
#   O=OK(全部子测试通过) P=PASS(单测试文件通过，reftest 也算此列)
#   F=FAIL E=ERROR T=TIMEOUT S=SKIPPED(浏览器未执行) C=CRASH PF=PRECONDITION_FAILED
# 文件级「全过」= s ∈ {O, P}；reftest 文件的 c 恒为 [0, 0]。
WPTFYI_FULL_PASS = frozenset({"O", "P"})

# zero-wpt-runner HarnessStatus：全过要求全部子测试 Pass；
# 中性状态（不通过率计账但也不算过）单列，报告里如实展示。
ZW_NEUTRAL_STATUS = frozenset({"Unsupported", "NotRun", "PreconditionFailed"})

# 环境受限标记：失败信息含这些子串的子测试是语料/宿主边界（非引擎差距）。
# runner 侧对静态语料无法执行的服务端行为打 `zw-static-corpus:` 前缀。
DEFAULT_ENV_MARKERS = ["zw-static-corpus"]

# reftest 大语料走外部 repo（zeroweb-wpt-data，按 tag 固定），无上游 revision pin。
REFTEST_CORPUS_NOTE = "外部 repo zeroweb-wpt-data（tag 固定），无上游 revision pin"


class ToolError(SystemExit):
    """带用户可读消息的失败出口；不打印堆栈。"""

    def __init__(self, message: str, code: int = 1):
        super().__init__(code)
        self.message = message


# ---------------------------------------------------------------------------
# 阶段 0：WPT_REV pin 台账
# ---------------------------------------------------------------------------

_WPT_REV_RE = re.compile(r'^WPT_REV="([0-9a-f]{40})"\s*$', re.M)


def collect_wpt_revs(scripts_dir: Path = SCRIPTS_DIR) -> list[tuple[str, str]]:
    """扫描 fetch 脚本，返回 (相对路径, revision) 列表；无 pin 的脚本跳过。"""
    found: list[tuple[str, str]] = []
    for pattern in ("*.sh", "goals/*.sh"):
        for script in sorted(scripts_dir.glob(pattern)):
            text = script.read_text(encoding="utf-8", errors="replace")
            for rev in _WPT_REV_RE.findall(text):
                found.append((script.relative_to(scripts_dir).as_posix(), rev))
    return found


def cmd_revisions(_args: argparse.Namespace) -> None:
    rows = collect_wpt_revs()
    if not rows:
        raise ToolError(f"未在 {SCRIPTS_DIR} 下扫到 WPT_REV pin")
    by_rev: dict[str, int] = defaultdict(int)
    for script, rev in rows:
        print(f"{script:55s} {rev}")
        by_rev[rev] += 1
    print()
    for rev, count in sorted(by_rev.items(), key=lambda item: -item[1]):
        print(f"{rev}  ×{count} 个脚本")
    print(f"reftest 大语料: {REFTEST_CORPUS_NOTE}")


# ---------------------------------------------------------------------------
# 阶段 1：fetch + gap
# ---------------------------------------------------------------------------


def _http_get(url: str, timeout: int = DEFAULT_TIMEOUT) -> bytes:
    """带重试的 GET；urllib 遵循 HTTPS_PROXY 等代理环境变量。"""
    last_error: Exception | None = None
    for attempt in range(1, DOWNLOAD_RETRIES + 1):
        try:
            with urllib.request.urlopen(url, timeout=timeout) as response:
                return response.read()
        except Exception as error:  # 代理抖动/超时统一重试
            last_error = error
            if attempt < DOWNLOAD_RETRIES:
                print(f"  下载失败（第 {attempt} 次），重试: {error}", file=sys.stderr)
    raise ToolError(f"下载失败（已重试 {DOWNLOAD_RETRIES} 次）: {url}\n{last_error}")


def _atomic_write(path: Path, payload: bytes) -> None:
    """同目录临时文件 + replace；失败路径不触碰既有文件。"""
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_bytes(payload)
    tmp.replace(path)


def decode_summary(raw: bytes, source: str = "summary") -> dict:
    """summary_v2：实际分发是明文 JSON，文件名 .gz 名不副实；两种编码都兼容。

    逐条校验 {路径: {s: str, c: [passes, total]}} 形状——错误页/限流 JSON
    不允许进缓存，否则 gap 会产出空交集的假报告。
    """
    if raw[:2] == b"\x1f\x8b":
        try:
            raw = gzip.decompress(raw)
        except (OSError, EOFError) as error:
            raise ToolError(f"{source} gzip 解码失败（下载不完整？）: {error}") from error
    try:
        data = json.loads(raw.decode("utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"{source} 不是合法 JSON: {error}") from error
    if not isinstance(data, dict) or not data:
        raise ToolError(f"{source} 顶层须为非空 JSON 对象")
    for key, entry in data.items():
        if (
            not isinstance(entry, dict)
            or not isinstance(entry.get("s"), str)
            or not isinstance(entry.get("c"), list)
            or len(entry["c"]) != 2
            or not all(isinstance(n, int) for n in entry["c"])
        ):
            raise ToolError(f"{source} 条目形状非法: {key!r}")
    return data


def runs_url(products: str, labels: str, aligned: bool | None = True) -> str:
    query = f"products={products}&labels={labels}&max-count=1"
    if aligned is not None:
        query += f"&aligned={'true' if aligned else 'false'}"
    return f"{API_RUNS_URL}?{query}"


def fetch_aligned_runs(products: list[str]) -> list[dict]:
    raw = _http_get(runs_url(",".join(products), "stable"))
    try:
        runs = json.loads(raw)
    except (json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"runs 响应不是合法 JSON: {error}") from error
    if not isinstance(runs, list) or len(runs) != len(products):
        raise ToolError(f"aligned run 数量不符：期望 {len(products)}")
    if {r.get("browser_name") for r in runs} != set(products):
        raise ToolError(f"run 产品集不符：{[r.get('browser_name') for r in runs]}")
    for run in runs:
        if not run.get("results_url"):
            raise ToolError(f"run 缺 results_url: {run.get('browser_name')}")
    revisions = {run.get("revision") for run in runs}
    if len(revisions) != 1:
        raise ToolError(f"aligned run revision 不一致: {sorted(revisions)}")
    return runs


def fetch_compare_run(product: str, label: str) -> dict:
    """对照产品取最新单产品 run：不要求与三家 aligned（其无 stable 频道）。"""
    raw = _http_get(runs_url(product, label, aligned=None))
    try:
        runs = json.loads(raw)
    except (json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"runs 响应不是合法 JSON: {error}") from error
    if not isinstance(runs, list) or len(runs) != 1:
        raise ToolError(f"{product} 对照 run 数量不符：期望 1")
    run = runs[0]
    if run.get("browser_name") != product or not run.get("results_url"):
        raise ToolError(f"{product} 对照 run 形状非法")
    return run


def cmd_fetch(args: argparse.Namespace) -> None:
    cache = Path(args.cache)
    cache.mkdir(parents=True, exist_ok=True)
    products = args.products.split(",")

    runs_path = cache / "runs.json"
    summaries_ok = all((cache / f"summary-{p}.json").exists() for p in products)
    if runs_path.exists() and summaries_ok and not args.refresh:
        print(f"缓存已存在（{cache}），--refresh 可强制刷新")
        return

    # 全部下载并校验成功后才落盘：半新半旧的缓存（如 chrome@B + 其余@A）
    # 会让 gap 把不同代的 run 当 aligned 口径对比，且普通 fetch 会因文件
    # 齐全而永远跳过修复。
    runs = fetch_aligned_runs(products)
    downloaded: list[tuple[str, bytes]] = []
    for run in runs:
        product = run["browser_name"]
        print(f"下载 {product} {run['browser_version']} @ {run['revision']} ...")
        raw = _http_get(run["results_url"], timeout=args.timeout)
        summary = decode_summary(raw, source=f"{product} summary")
        payload = json.dumps(summary, ensure_ascii=False).encode("utf-8")
        downloaded.append((product, payload))
    # 对照产品独立拉取：失败只降级为警告（对照列缺席），不阻塞三家 baseline；
    # 本地补拉对照列用 fetch --refresh（缓存完整性判定只看 aligned 三家）。
    aligned_sha = resolve_full_revision(runs[0])
    compare_runs: list[dict] = []
    for product, label in COMPARE_PRODUCTS.items():
        try:
            run = fetch_compare_run(product, label)
            compare_sha = resolve_full_revision(run)
            if compare_sha != aligned_sha:
                raise ToolError(
                    f"对照 revision {compare_sha} 与 aligned {aligned_sha} 不同，不混入同版本对照"
                )
            print(f"下载对照 {product} {run['browser_version']} @ {compare_sha} ...")
            raw = _http_get(run["results_url"], timeout=args.timeout)
            summary = decode_summary(raw, source=f"{product} summary")
        except ToolError as error:
            print(
                f"  警告：对照产品 {product} 不同版本或拉取失败，本次无该对照列: {error}",
                file=sys.stderr,
            )
            continue
        payload = json.dumps(summary, ensure_ascii=False).encode("utf-8")
        downloaded.append((product, payload))
        compare_runs.append(run)
    for product, payload in downloaded:
        _atomic_write(cache / f"summary-{product}.json", payload)
    _atomic_write(
        runs_path, json.dumps(runs, ensure_ascii=False, indent=1).encode("utf-8")
    )
    _atomic_write(
        cache / "compare-runs.json",
        json.dumps(compare_runs, ensure_ascii=False, indent=1).encode("utf-8"),
    )
    if sorted(products) == sorted(DEFAULT_PRODUCTS):
        try:
            lock = _build_aligned_lock(runs, cache, products)
        except ToolError as error:
            print(f"  警告：版本锁生成失败（不阻塞既有缓存）: {error}", file=sys.stderr)
        else:
            _atomic_write(
                cache / "aligned-lock.json",
                json.dumps(lock, ensure_ascii=False, indent=1).encode("utf-8"),
            )
    for run in runs + compare_runs:
        print(
            f"  {run['browser_name']}: {run['browser_version']}"
            f" @ {run['revision']}（{run['created_at']}）"
        )


def normalize_path(path: str) -> str:
    """wpt.fyi 的 key 带前导斜杠，runner case 名不带；统一补齐。"""
    return path if path.startswith("/") else "/" + path


# runner 以 .js 源文件名上报，wpt.fyi 收录生成后的 HTML 变体；候选按 ZW 实际
# 执行 scope 排序——.any.js 的 window 面是 .any.html，worker 变体仅作兜底。
# 注意 wpt.fyi 对 .js 源名也可能有 s='S' 的占位条目（浏览器未执行源文件），
# 真实结果在变体上，因此带变体规则的路径永远变体优先、exact 兜底。
_VARIANT_RULES = [
    (".any.sharedworker.js", (".any.sharedworker.html",)),
    (".any.serviceworker.js", (".any.serviceworker.html",)),
    (".any.worker.js", (".any.worker.html",)),
    (".any.js", (".any.html", ".any.worker.html")),
    (".window.js", (".window.html",)),
    (".sharedworker.js", (".sharedworker.html",)),
    (".serviceworker.js", (".serviceworker.html",)),
    (".worker.js", (".worker.html",)),
]


def variant_candidates(path: str) -> list[str]:
    base, sep, query = path.partition("?")
    q = f"?{query}" if sep else ""
    for suffix, variants in _VARIANT_RULES:
        if base.endswith(suffix):
            stem = base[: -len(suffix)]
            return [stem + variant + q for variant in variants]
    return []


def _explicit_window_variant(
    name: str, candidates: list[str], runner_names
) -> str | None:
    """`.any.js` 同时还上报了 `.any.worker.js` 时，源名只能指 window 变体。

    WPT `.any.js` 同时生成 `.any.html`（window）和 `.any.worker.html`（worker）。
    有些通道（如 testharness-webcrypto）直接以源名上报 window 腿、以
    `.any.worker.js` 上报 worker 腿；此时两者同时存在，把源名解析到
    `.any.html` 有明确证据，不属于在多变体间无依据择优选 window。未上报
    worker 腿时仍保持歧义、不猜测。
    """
    base, sep, query = name.partition("?")
    if not base.endswith(".any.js") or not runner_names:
        return None
    sibling = base[: -len(".any.js")] + ".any.worker.js"
    if sep:
        sibling += f"?{query}"
    if sibling not in runner_names:
        return None
    window = base[: -len(".any.js")] + ".any.html"
    if sep:
        window += f"?{query}"
    return window if window in candidates else None


def load_zw_reftest_results(path: Path, data: dict) -> dict[str, dict]:
    """加载 zero-wpt-runner `reftest-upstream --json` 输出。

    reftest 文件无子测试（与 wpt.fyi `c=[0,0]` 同口径），`passes=total=0` 避免
    污染 testharness 子测试分母与通过率，同时以 `full_pass=passed` 参与文件级
    覆盖、全过与 gap 判定，并保留 DC-14 严格可信/近纯色审计字段。
    """
    results = data.get("results")
    if not isinstance(results, list):
        raise ToolError(f"{path} reftest JSON 缺少 results 数组")

    files: dict[str, dict] = {}
    seen: set[str] = set()
    for entry in results:
        if (
            not isinstance(entry, dict)
            or not isinstance(entry.get("id"), str)
            or not isinstance(entry.get("passed"), bool)
        ):
            raise ToolError(f"{path} reftest 条目非法: {entry!r}")
        name = normalize_path(entry["id"])
        if name in seen:
            files[name]["suspicious"] = True
            continue
        seen.add(name)
        file_like = "." in name.rstrip("/").rsplit("/", 1)[-1]
        passed = entry["passed"]
        strict_passed = entry.get("strict_passed")
        test_near_solid = entry.get("test_near_solid")
        files[name] = {
            "passes": 0,
            "fails": 0,
            "neutral": 0,
            "total": 0,
            "full_pass": passed,
            "suspicious": not file_like,
            "env_fails": 0,
            "env_limited": False,
            "is_reftest": True,
            "strict_passed": bool(strict_passed) if isinstance(strict_passed, bool) else passed,
            "test_near_solid": bool(test_near_solid) if isinstance(test_near_solid, bool) else False,
            "status_counts": {"Pass" if passed else "Fail": 1},
            "outcomes": {"*": "Pass" if passed else "Fail"},
        }
    return files


def load_zw_results(path: Path, env_markers: list[str]) -> dict[str, dict]:
    """加载 zero-wpt-runner `--json` 输出。

    同时支持两类格式：
    - testharness：`[[case, subtests], ...]`
    - reftest：`{"kind": "reftest", "results": [{"id": ..., "passed": ...}, ...]}`

    返回 {规范路径: {passes, fails, neutral, total, full_pass, suspicious,
    env_fails, env_limited, is_reftest, ...}}。子测试条目形状非法直接报错（runner
    是自家工具，畸形输出意味着 runner 侧 bug，静默计 Fail 会污染 gap 清单）。
    空文件（套件崩在产出任何 JSON 前，shell 重定向已建文件）按未跑同态
    返回空集并告警——与分片「该面记 0」容错契约一致；非空畸形仍硬错。
    """
    try:
        raw = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise ToolError(f"读取 ZeroWeb 结果失败 {path}: {error}") from error
    if not raw.strip():
        print(f"警告: {path} 为空——套件未产出结果，按未跑同态记账", file=sys.stderr)
        return {}
    try:
        cases = json.loads(raw)
    except json.JSONDecodeError as error:
        raise ToolError(f"读取 ZeroWeb 结果失败 {path}: {error}") from error
    if isinstance(cases, dict) and (
        cases.get("kind") == "reftest" or isinstance(cases.get("results"), list)
    ):
        return load_zw_reftest_results(path, cases)
    if not isinstance(cases, list):
        raise ToolError(f"{path} 顶层不是数组或 reftest 对象——确认是 zero-wpt-runner --json 输出")

    files: dict[str, dict] = {}
    seen: set[str] = set()
    for entry in cases:
        if (
            not isinstance(entry, list)
            or len(entry) != 2
            or not isinstance(entry[0], str)
            or not isinstance(entry[1], list)
        ):
            raise ToolError(f"{path} 存在非法条目 {entry!r}")
        raw_path, subtests = entry
        name = normalize_path(raw_path)
        if name in seen:
            # 同名多 scope 的结果无法映射到单一上游变体，标可疑不入分类。
            files[name]["suspicious"] = True
            continue
        seen.add(name)
        passes = fails = neutral = env_fails = 0
        status_counts: dict[str, int] = {}
        outcomes: dict[str, str] = {}
        for subtest in subtests:
            if not isinstance(subtest, dict) or not isinstance(
                subtest.get("status"), str
            ):
                raise ToolError(f"{path} 子测试条目非法: {subtest!r}")
            status = subtest["status"]
            message = subtest.get("message")
            status_counts[status] = status_counts.get(status, 0) + 1
            sub_name = subtest.get("name")
            if isinstance(sub_name, str):
                if sub_name in outcomes and outcomes[sub_name] != status:
                    outcomes[sub_name] = "<conflict>"
                else:
                    outcomes[sub_name] = status
            if status == "Pass":
                passes += 1
                continue
            if status in ZW_NEUTRAL_STATUS:
                neutral += 1
            else:
                fails += 1
            if isinstance(message, str) and any(
                marker in message for marker in env_markers
            ):
                env_fails += 1
        total = len(subtests)
        # runner 引导失败会输出目录名等伪 case（无扩展名、无子测试）——
        # 都属 runner 侧可疑输出，不参与分类，单独计数。
        file_like = "." in name.rstrip("/").rsplit("/", 1)[-1]
        suspicious = total == 0 or not file_like
        files[name] = {
            "passes": passes,
            "fails": fails,
            "neutral": neutral,
            "total": total,
            "full_pass": total > 0 and fails == 0 and neutral == 0,
            "suspicious": suspicious,
            "env_fails": env_fails,
            "env_limited": False,
            "is_reftest": False,
            "status_counts": status_counts,
            "outcomes": outcomes,
            "conflict": False,
        }
        if not files[name]["full_pass"] and env_fails > 0:
            not_pass = fails + neutral
            # 全部未过子测试都是环境受限 → 语料边界，不是引擎差距。
            files[name]["env_limited"] = env_fails == not_pass
    return files


def load_summary(path: Path) -> dict:
    try:
        return decode_summary(path.read_bytes(), source=str(path))
    except OSError as error:
        raise ToolError(f"读取 wpt.fyi summary 失败 {path}: {error}") from error


def load_runs(cache: Path) -> list[dict]:
    """读取并校验 runs.json：形状、产品字段与 revision 一致性（防半新半旧）。"""
    runs_path = cache / "runs.json"
    try:
        runs = json.loads(runs_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
        raise ToolError(f"读取缓存失败 {runs_path}（先 fetch 刷新）: {error}") from error
    if (
        not isinstance(runs, list)
        or not runs
        or any(
            not isinstance(r, dict)
            or not isinstance(r.get("browser_name"), str)
            or not isinstance(r.get("revision"), str)
            for r in runs
        )
    ):
        raise ToolError(f"{runs_path} 形状非法——用 fetch --refresh 重新拉取")
    if len({r["revision"] for r in runs}) != 1:
        raise ToolError(
            f"{runs_path} 内 revision 不一致（缓存半新半旧）——用 fetch --refresh 重新拉取"
        )
    return runs


def load_compare(cache: Path, aligned_revision: str | None = None) -> tuple[list[dict], dict[str, dict]]:
    """对照产品的 runs 元数据与 summaries；只收与 aligned 同完整 SHA 的对照，
    缺失/损坏整体降级为空——对照列可缺席，不能像 aligned 三家那样阻塞报告。"""
    try:
        runs = json.loads(
            (cache / "compare-runs.json").read_text(encoding="utf-8")
        )
    except (OSError, json.JSONDecodeError, UnicodeDecodeError):
        return [], {}
    if not isinstance(runs, list):
        return [], {}
    runs = [
        r
        for r in runs
        if isinstance(r, dict) and isinstance(r.get("browser_name"), str)
    ]
    if aligned_revision:
        same_rev = []
        for run in runs:
            try:
                if resolve_full_revision(run) == aligned_revision:
                    same_rev.append(run)
            except ToolError:
                continue
        runs = same_rev
    summaries: dict[str, dict] = {}
    for run in runs:
        try:
            summaries[run["browser_name"]] = load_summary(
                cache / f"summary-{run['browser_name']}.json"
            )
        except ToolError:
            return [], {}
    return runs, summaries


def classify(zw_files: dict, summaries: dict[str, dict]) -> dict:
    """按完整交集口径分类：路径必须在全部浏览器 summary 中对齐到同一文件。

    带变体规则的路径（.js 源名）变体优先，且要求同一候选变体在三家都存在
    （杜绝三家各比各的生成文件）；变体齐才用 exact 兜底。任一浏览器对不齐
    → coverage_missing（不对齐的测试不强行判定）；ZeroWeb 侧可疑条目 →
    skipped_suspicious，同样不入分类。
    """
    buckets: dict[str, list] = {
        k: []
        for k in (
            "gap_core", "gap_partial", "both_fail", "zw_strong", "both_pass",
            "zw_env_limited",
        )
    }
    coverage_missing = 0
    skipped_suspicious = 0
    skipped_conflict = 0
    ambiguous_variant = 0
    variant_resolved = 0

    for name, zw in zw_files.items():
        if zw.get("conflict"):
            skipped_conflict += 1
            continue
        if zw["suspicious"]:
            skipped_suspicious += 1
            continue
        entries = None
        resolved_by_variant = False
        matched = [
            candidate for candidate in variant_candidates(name)
            if all(candidate in summary for summary in summaries.values())
        ]
        if len(matched) > 1:
            explicit = _explicit_window_variant(name, matched, zw_files)
            if explicit is None:
                ambiguous_variant += 1
                coverage_missing += 1
                continue
            matched = [explicit]
        if len(matched) == 1:
            candidate = matched[0]
            entries = {product: summary[candidate] for product, summary in summaries.items()}
            resolved_by_variant = True
        if entries is None:
            exact = {product: s.get(name) for product, s in summaries.items()}
            if all(entry is not None for entry in exact.values()):
                entries = exact
        if entries is None:
            coverage_missing += 1
            continue
        if resolved_by_variant:
            variant_resolved += 1
        browser_ok = {
            product: entry["s"] in WPTFYI_FULL_PASS
            for product, entry in entries.items()
        }
        all_ok = all(browser_ok.values())
        any_ok = any(browser_ok.values())
        item = {
            "path": name,
            "zw": {
                k: zw[k] for k in ("passes", "fails", "neutral", "total")
            },
            "browsers": {
                product: [entry["c"][0], entry["c"][1]]
                for product, entry in entries.items()
            },
        }
        if zw["full_pass"] and all_ok:
            buckets["both_pass"].append(item)
        elif zw["env_limited"]:
            # 全部失败都命中环境受限标记：语料边界，先于 gap 分类。
            buckets["zw_env_limited"].append(item)
        elif not zw["full_pass"] and all_ok:
            buckets["gap_core"].append(item)
        elif not zw["full_pass"] and any_ok:
            buckets["gap_partial"].append(item)
        elif not zw["full_pass"]:
            buckets["both_fail"].append(item)
        else:
            buckets["zw_strong"].append(item)

    return {
        "buckets": buckets,
        "coverage_missing": coverage_missing,
        "skipped_suspicious": skipped_suspicious,
        "skipped_conflict": skipped_conflict,
        "ambiguous_variant": ambiguous_variant,
        "variant_resolved": variant_resolved,
    }


def topdir(path: str) -> str:
    return path.lstrip("/").split("/", 1)[0]


BUCKET_KEYS = (
    "gap_core", "gap_partial", "both_fail", "zw_strong", "both_pass",
    "zw_env_limited",
)


def empty_stat() -> dict:
    return {key: 0 for key in ("intersection", *BUCKET_KEYS)}


def aggregate(buckets: dict, by_key) -> dict[str, dict]:
    stats: dict[str, dict] = defaultdict(empty_stat)
    for bucket, items in buckets.items():
        for item in items:
            key = by_key(item)
            stats[key][bucket] += 1
            stats[key]["intersection"] += 1
    return dict(stats)


def build_meta(runs: list[dict], compare_runs: list[dict] | None = None) -> dict:
    meta = {
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "runs": [
            {
                "browser": r["browser_name"],
                "version": r["browser_version"],
                "revision": r["revision"],
                "created_at": r["created_at"],
            }
            for r in runs
        ],
        "corpus_revs": sorted({rev for _, rev in collect_wpt_revs()}),
        "reftest_corpus": REFTEST_CORPUS_NOTE,
    }
    if compare_runs:
        meta["compare_runs"] = [
            {
                "browser": r["browser_name"],
                "version": r["browser_version"],
                "revision": r["revision"],
                "created_at": r["created_at"],
            }
            for r in compare_runs
        ]
    return meta


def cmd_gap(args: argparse.Namespace) -> None:
    if any(not marker.strip() for marker in args.env_marker):
        raise ToolError("--env-marker 不能为空字符串（空子串命中一切失败信息）")
    cache = Path(args.cache)
    runs = load_runs(cache)
    products = [run["browser_name"] for run in runs]
    summaries = {
        product: load_summary(cache / f"summary-{product}.json")
        for product in products
    }

    results_dir = Path(args.results)
    result_files = runner_result_files(results_dir)
    if not result_files:
        raise ToolError(f"{results_dir} 下没有 *.json 结果文件")

    out_md = Path(args.out)
    if out_md.suffix == ".json":
        raise ToolError(
            "--out 需为 .md 路径（同名 .json 会作为数据输出，避免自覆写）"
        )

    per_suite: dict[str, dict] = {}
    all_buckets = {key: [] for key in BUCKET_KEYS}
    total_missing = 0
    total_suspicious = 0
    total_variant = 0
    for path in result_files:
        files = load_zw_results(path, args.env_marker)
        result = classify(files, summaries)
        per_suite[path.stem] = {
            "files": len(files),
            "intersection": sum(len(v) for v in result["buckets"].values()),
            "coverage_missing": result["coverage_missing"],
            "skipped_suspicious": result["skipped_suspicious"],
            "variant_resolved": result["variant_resolved"],
            **{k: len(v) for k, v in result["buckets"].items()},
        }
        for bucket, items in result["buckets"].items():
            for item in items:
                item["suite"] = path.stem
            all_buckets[bucket].extend(items)
        total_missing += result["coverage_missing"]
        total_suspicious += result["skipped_suspicious"]
        total_variant += result["variant_resolved"]

    out_md.parent.mkdir(parents=True, exist_ok=True)
    out_md.write_text(
        render_markdown(
            runs, per_suite, all_buckets, total_missing, total_suspicious, total_variant
        ),
        encoding="utf-8",
    )
    out_json = out_md.with_suffix(".json")
    out_json.write_text(
        json.dumps(
            {
                "meta": build_meta(runs),
                "suites": per_suite,
                "topdirs": aggregate(all_buckets, lambda i: topdir(i["path"])),
                **all_buckets,
            },
            ensure_ascii=False,
            indent=1,
        ),
        encoding="utf-8",
    )
    print(f"报告: {out_md}\n数据: {out_json}")
    counts = " ".join(f"{k}={len(all_buckets[k])}" for k in BUCKET_KEYS)
    print(
        f"{counts} coverage_missing={total_missing}"
        f" suspicious={total_suspicious} variant_resolved={total_variant}"
    )


def render_markdown(
    runs: list[dict],
    per_suite: dict,
    buckets: dict,
    total_missing: int,
    total_suspicious: int,
    total_variant: int,
) -> str:
    lines: list[str] = []
    lines.append("# ZeroWeb vs wpt.fyi 三浏览器差距分析")
    lines.append("")
    lines.append(f"生成时间：{datetime.now(timezone.utc).isoformat(timespec='seconds')}")
    lines.append("")
    lines.append("## 口径")
    lines.append("")
    lines.append("- 浏览器基准：wpt.fyi aligned stable run（同一上游 revision）：")
    for run in runs:
        lines.append(
            f"  - {run['browser_name']} {run['browser_version']} @ {run['revision']}"
            f"（{run['created_at']}）"
        )
    corpus_revs = sorted({rev for _, rev in collect_wpt_revs()})
    lines.append(
        f"- ZeroWeb 语料 pin：{', '.join(corpus_revs)}；reftest 大语料{REFTEST_CORPUS_NOTE}"
        "——与 run revision 存在时间漂移，同路径下测试内容可能已变。"
    )
    lines.append(
        "- 文件级「全过」：ZeroWeb 侧全部子测试 Pass；浏览器侧 summary `s ∈ {O, P}`。"
        "浏览器侧 S（SKIPPED，未执行）/E/T/C 都按未全过记账。"
    )
    lines.append(
        "- 只对三家浏览器 summary 都对齐到同一文件的路径判定（完整交集），"
        f"交集外路径 {total_missing} 条不计入任何分类。"
    )
    lines.append(
        f"- ZeroWeb 侧可疑条目共 {total_suspicious} 条（空 subtests / 无扩展名伪"
        " case / 同名重复），不参与分类。"
    )
    lines.append(
        f"- 变体解析：{total_variant} 条 .js 源名按生成变体（.any.html 等）匹配，"
        "候选取 ZW 实际执行的 window scope 优先，且要求三家对齐同一候选文件。"
    )
    lines.append("")
    lines.append("## 分套件汇总")
    lines.append("")
    lines.append(
        "| 套件 | 文件 | 交集 | gap_core | gap_partial | both_fail"
        " | zw_strong | both_pass | 环境受限 | 交集外 | 可疑 |"
    )
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for suite in sorted(per_suite):
        s = per_suite[suite]
        lines.append(
            f"| {suite} | {s['files']} | {s['intersection']} | {s['gap_core']} "
            f"| {s['gap_partial']} | {s['both_fail']} | {s['zw_strong']} "
            f"| {s['both_pass']} | {s['zw_env_limited']} "
            f"| {s['coverage_missing']} | {s['skipped_suspicious']} |"
        )
    lines.append("")

    topdir_stats = aggregate(buckets, lambda i: topdir(i["path"]))
    lines.append("## 分目录汇总（交集内）")
    lines.append("")
    lines.append(
        "| 目录 | 交集 | gap_core | gap_partial | both_fail | zw_strong"
        " | both_pass | 环境受限 |"
    )
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|")
    for td, s in sorted(topdir_stats.items(), key=lambda kv: -kv[1]["gap_core"]):
        lines.append(
            f"| {td} | {s['intersection']} | {s['gap_core']} | {s['gap_partial']} "
            f"| {s['both_fail']} | {s['zw_strong']} | {s['both_pass']} "
            f"| {s['zw_env_limited']} |"
        )
    lines.append("")

    sections = [
        ("gap_core", "gap_core：三家全过、ZeroWeb 未全过（最高价值）", 200),
        ("gap_partial", "gap_partial：至少一家全过、ZeroWeb 未全过", 200),
        (
            "zw_env_limited",
            "zw_env_limited：环境受限（失败全命中标记，语料边界不计入 gap）",
            100,
        ),
        ("zw_strong", "zw_strong：ZeroWeb 全过、至少一家未全过", 100),
        (
            "both_fail",
            "both_fail：交集内没有一方全过（上游脆/规范歧义/三家均未执行，降优先级）",
            100,
        ),
    ]
    for bucket, title, limit in sections:
        items = sorted(buckets[bucket], key=lambda i: (-i["zw"]["fails"], i["path"]))
        lines.append(f"## {title}（{len(items)} 条）")
        lines.append("")
        for item in items[:limit]:
            zw = item["zw"]
            if zw["total"] == 0:
                status_text = "reftest:pass" if bucket in ("both_pass", "zw_strong") else "reftest:fail"
                lines.append(f"- `{item['path']}`（{item['suite']}：{status_text}）")
            else:
                neutral = f" neutral={zw['neutral']}" if zw["neutral"] else ""
                lines.append(
                    f"- `{item['path']}`（{item['suite']}："
                    f"{zw['passes']}/{zw['total']}{neutral}）"
                )
        if len(items) > limit:
            lines.append(f"- … 其余 {len(items) - limit} 条见同名 .json")
        lines.append("")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# 阶段 2：全量对账（coverage）
# ---------------------------------------------------------------------------

# 分组累计器字段：den_* 是全量分母，zw_* 是 ZeroWeb 分子/缺口分解。
COVERAGE_GROUP_KEYS = (
    "den_files", "covered_files", "full_pass_files",
    "den_subtests", "zw_passes", "zw_env_fails",
)

# 环比护栏阈值：语料缺失类事故产出合法 JSON（tests:0 Timeout / 页面级 Fail），
# 分片 job 与聚合 job 都不会红——coverage-2026-10-29 的 encoding 面
# 361578P→1317P 塌了两天无人知晓，靠人眼对账才发现。这里与同目录最近一份
# 既有快照按 topdir 比对通过数，跌幅同时越过相对与绝对地板才记回归（滤掉
# 上游刷新、skip 变动等小抖动）。命中即打 ::error 注解、快照打回归旗标、
# 以 GUARD_EXIT 退出——weekly.yml 的快照回写步骤 if: success() 会跳过提交，
# 坏快照不覆盖上一份，artifact（if: always()）仍保留现场。
GUARD_DROP_RATIO = 0.2
GUARD_DROP_FLOOR = 1000
# 绝对跌幅兜底：超体量目录（如 encoding 115 万子测试）单分片 503 丢失 ~17 万子测试
# 仅占 14.7%，会钻过 20% 相对阈值污染 main 快照（303026db5 实证）。单 topdir 净跌
# ≥ 15,000 子测试即触发护栏。
GUARD_ABS_DROP_FLOOR = 15000
GUARD_EXIT = 3


def build_universe(summaries: dict[str, dict]) -> dict[str, int]:
    """全量分母清单：三家 summary 的并集路径 → 子测试基准（三家 c[1] 最大值）。

    浏览器 skip 的文件 c=[0,0] 不代表上游没有子测试；ZeroWeb 跑到的文件
    会在对账时用 max(浏览器, ZW 实际) 修正分母，未跑到的维持浏览器基准。
    """
    universe: dict[str, int] = {}
    for summary in summaries.values():
        for path, entry in summary.items():
            total = entry["c"][1]
            if path not in universe or total > universe[path]:
                universe[path] = total
    return universe


def merge_zw_results(
    result_files: list[Path], env_markers: list[str]
) -> tuple[dict[str, dict], int, int]:
    """多套件 --json 结果按路径合并成单一分子视图。

    同一上游文件被多个套件跑到时取 (total, passes) 最大的一条——代表最
    完整的一次执行，避免分子双记；伪 case（suspicious）不参与记账，单独
    计数报告。返回 (合并结果, 可疑条数, 跨套件重复条数)。
    """
    merged: dict[str, dict] = {}
    suspicious = 0
    multi_suite = 0
    for path in result_files:
        for name, zw in load_zw_results(path, env_markers).items():
            if zw["suspicious"]:
                suspicious += 1
                continue
            if name in merged:
                multi_suite += 1
                prev = merged[name]
                if prev.get("outcomes") and zw.get("outcomes") and prev["outcomes"] != zw["outcomes"]:
                    prev["conflict"] = True
                    prev.setdefault("conflict_sources", []).append(path.name)
                elif (zw["total"], zw["passes"], int(zw["full_pass"])) > (
                    prev["total"], prev["passes"], int(prev["full_pass"])
                ):
                    if prev.get("conflict"):
                        zw["conflict"] = True
                    merged[name] = zw
            else:
                merged[name] = zw
    return merged, suspicious, multi_suite


def resolve_to_universe(
    name: str,
    universe: dict[str, int],
    sliced_index: dict[str, dict] | None = None,
    runner_names=None,
) -> str | None:
    """ZeroWeb 上报名 → 全量清单路径：变体按执行 scope 优先，exact 兜底，
    最后分片组兜底。

    清单里完全没有（上游改名/删除，或三家均未收录该路径）返回 None——
    该结果不进分子也不进分母，单独计数。

    分片组兜底：wpt.fyi 对超大文件按 `?N-M` 分片收录（整文件路径不在清单），
    ZW 整文件结果按变体规则解析不到。返回分片组 base 键（不在 universe），
    调用方按 [`build_sliced_totals`] 条目记账。

    同源多变体都在清单时，只有 `runner_names` 同时含明确的 `.any.worker.js`
    结果才把 `.any.js` 源名解析到 window `.any.html`；否则仍拒绝猜测。
    """
    matched = [c for c in variant_candidates(name) if c in universe]
    if len(matched) == 1:
        return matched[0]
    if len(matched) > 1:
        return _explicit_window_variant(name, matched, runner_names)
    if name in universe:
        return name
    if sliced_index:
        matched = [c for c in variant_candidates(name) if c in sliced_index]
        if len(matched) == 1:
            return matched[0]
        if len(matched) > 1:
            return _explicit_window_variant(name, matched, runner_names)
        if name in sliced_index:
            return name
    return None


def build_sliced_totals(summaries: dict[str, dict]) -> dict[str, dict]:
    """仅合并同 base 内计划可证明互斥的数字切片；普通 query 不合并。"""
    paths_by_base: dict[str, set[str]] = defaultdict(set)
    totals_by_base: dict[str, dict[str, int]] = defaultdict(dict)
    for product, summary in summaries.items():
        merged, _diags = merge_slice_groups(summary)
        for base, item in merged.items():
            paths_by_base[base].update(item["paths"])
            totals_by_base[base][product] = item["total"]
    return {
        base: {
            "paths": sorted(paths_by_base[base]),
            "total": max(totals_by_base[base].values()),
        }
        for base in paths_by_base
    }

def group_key(path: str) -> str:
    """目录部分，最多两级：/dom/events/x.html → dom/events，
    /a/one.html → a，顶层文件 → (root)。"""
    parts = path.lstrip("/").split("/")[:-1]
    if not parts:
        return "(root)"
    return "/".join(parts[:2])


def aggregate_groups_to_topdir(groups: dict[str, dict]) -> dict[str, dict]:
    tops: dict[str, dict] = defaultdict(lambda: {k: 0 for k in COVERAGE_GROUP_KEYS})
    for key, stats in groups.items():
        target = tops[key.split("/")[0]]
        for k in COVERAGE_GROUP_KEYS:
            target[k] += stats[k]
    return dict(tops)


def guard_against_previous(out_md: Path, groups: dict[str, dict]) -> list[str]:
    """与 out_md 同目录最近一份既有快照比对 topdir 通过数，返回回归描述列表。

    「既有」排除本次输出同名 .json（同日重跑对比的是更早一份）；目录里没有
    既有快照（首跑/新目录）或解析失败时跳过护栏——护栏自身不得成为出数障碍。
    语料 pin 集合变化时也不比较：跨 pin 的通过数变化属于版本迁移，不是回归。
    """
    previous_name = out_md.with_suffix(".json").name
    candidates = sorted(
        p for p in out_md.parent.glob("coverage-*.json") if p.name != previous_name
    )
    if not candidates:
        return []
    try:
        previous = json.loads(candidates[-1].read_text(encoding="utf-8"))
        old_tops = aggregate_groups_to_topdir(previous["groups"])
    except (OSError, ValueError, KeyError, TypeError):
        print(
            f"::warning::环比护栏跳过：无法解析既有快照 {candidates[-1].name}",
        )
        return []
    prev_revs = previous.get("meta", {}).get("corpus_revs")
    current_revs = sorted({rev for _, rev in collect_wpt_revs()})
    if prev_revs and current_revs and set(prev_revs) != set(current_revs):
        print(
            f"::warning::环比护栏跳过：语料 pin 变更 {sorted(prev_revs)} -> {current_revs}；"
            "跨 pin 差异单独归因，不与旧快照直接比通过数"
        )
        return []
    new_tops = aggregate_groups_to_topdir(groups)
    regressions = []
    for topdir in sorted(new_tops):
        old_passes = old_tops.get(topdir, {}).get("zw_passes", 0)
        if old_passes <= 0:
            continue
        drop = old_passes - new_tops[topdir]["zw_passes"]
        if drop >= GUARD_ABS_DROP_FLOOR or (
            drop >= GUARD_DROP_FLOOR and drop >= old_passes * GUARD_DROP_RATIO
        ):
            regressions.append(
                f"{topdir}: {old_passes}→{new_tops[topdir]['zw_passes']}"
                f"（−{drop}，跌幅 {drop / old_passes:.0%}）"
            )
    return regressions


def browser_totals(summaries: dict[str, dict]) -> dict[str, dict]:
    """各浏览器自己的全量口径（各自文件集，跨家分母不同，仅作对照）。"""
    rates: dict[str, dict] = {}
    for product, summary in summaries.items():
        passes = sum(entry["c"][0] for entry in summary.values())
        total = sum(entry["c"][1] for entry in summary.values())
        full = sum(1 for entry in summary.values() if entry["s"] in WPTFYI_FULL_PASS)
        rates[product] = {
            "full_pass_files": full,
            "den_files": len(summary),
            "subtest_passes": passes,
            "den_subtests": total,
            "pass_rate": round(passes / total, 4) if total else 0.0,
        }
    return rates


METRIC_SCOPES = (
    "all", "no_encoding", "no_test262", "double_excluded",
    "html_dom_css", "html", "dom", "css",
)


def _metric_topdir(path: str) -> str:
    return path.lstrip("/").split("?", 1)[0].split("/", 1)[0]


def _scope_match(path: str, scope: str) -> bool:
    top = _metric_topdir(path)
    is_enc = path.startswith("/encoding/")
    is_t262 = path.startswith("/third_party/test262/")
    if scope == "all":
        return True
    if scope == "no_encoding":
        return not is_enc
    if scope == "no_test262":
        return not is_t262
    if scope == "double_excluded":
        return not is_enc and not is_t262
    if scope == "html_dom_css":
        return top in ("html", "dom", "css")
    return top == scope


def compute_dual_metrics(summaries: dict[str, dict], zw_merged: dict[str, dict],
                         sliced_index: dict[str, dict], conflict_files: int = 0) -> dict:
    """FR-6/7 双口径指标、状态分解与严格子测交集可用性声明。"""
    universe = build_universe(summaries)
    covered: set[str] = set()
    accounts: list[tuple[list[str], int, dict | None]] = []
    runner_names = set(zw_merged)
    for name, zw in zw_merged.items():
        if zw.get("conflict"):
            continue
        target = resolve_to_universe(
            name, universe, None if zw.get("is_reftest") else sliced_index,
            runner_names,
        )
        if target is None:
            continue
        if target in universe:
            covered.add(target)
            accounts.append(([target], max(universe[target], zw["total"]), zw))
        else:
            sliced = sliced_index[target]
            covered.update(sliced["paths"])
            accounts.append((sliced["paths"], max(sliced["total"], zw["total"]), zw))
    for path, total in universe.items():
        if path not in covered:
            accounts.append(([path], total, None))
    scopes = {
        scope: {"den_files": 0, "covered_files": 0, "full_pass_files": 0,
                "den_subtests": 0, "zw_passes": 0}
        for scope in METRIC_SCOPES
    }
    raw_status: dict[str, int] = defaultdict(int)
    uncovered_subtests = 0
    env_limited_subtests = 0
    for paths, den, zw in accounts:
        base = paths[0]
        for scope in METRIC_SCOPES:
            if not _scope_match(base, scope):
                continue
            item = scopes[scope]
            item["den_files"] += len(paths)
            if zw is not None:
                item["covered_files"] += len(paths)
                item["full_pass_files"] += len(paths) if zw["full_pass"] else 0
            item["den_subtests"] += den
            if zw is not None:
                item["zw_passes"] += zw["passes"]
        if zw is None:
            uncovered_subtests += den
        else:
            for status, count in (zw.get("status_counts") or {}).items():
                raw_status[status] += count
            env_limited_subtests += zw.get("env_fails", 0)
    for scope, item in scopes.items():
        item["pass_rate"] = round(item["zw_passes"] / item["den_subtests"], 4) if item["den_subtests"] else 0.0
        item["coverage_file_rate"] = round(item["covered_files"] / item["den_files"], 4) if item["den_files"] else 0.0
    normalized = {
        "PASS": raw_status.get("Pass", 0),
        "FAIL": raw_status.get("Fail", 0),
        "TIMEOUT": raw_status.get("Timeout", 0),
        "CRASH": raw_status.get("Crash", 0) + raw_status.get("CrashOrTimeout", 0),
        "SKIP": raw_status.get("Skip", 0) + raw_status.get("Skipped", 0),
        "NOTRUN": raw_status.get("NotRun", 0),
        "PRECONDITION": raw_status.get("PreconditionFailed", 0),
        "UNSUPPORTED": raw_status.get("Unsupported", 0),
        "UNKNOWN": uncovered_subtests,
    }
    known = {"Pass", "Fail", "Timeout", "Crash", "CrashOrTimeout", "Skip", "Skipped",
             "NotRun", "PreconditionFailed", "Unsupported"}
    normalized["OTHER"] = sum(c for k, c in raw_status.items() if k not in known)
    return {
        "scopes": scopes,
        "status_raw": dict(sorted(raw_status.items())),
        "status_breakdown": normalized,
        "env_limited_subtests": env_limited_subtests,
        "conflict_files": conflict_files,
        "strict_subtest_comparison": {
            "available": False,
            "reason": "wpt.fyi summary_v2 只提供计数；无同名逐子测原始结果时不可计算严格子测交集（仅能做文件级或计数级近似）",
        },
    }


def cmd_coverage(args: argparse.Namespace) -> None:
    if any(not marker.strip() for marker in args.env_marker):
        raise ToolError("--env-marker 不能为空字符串（空子串命中一切失败信息）")
    cache = Path(args.cache)
    runs = load_runs(cache)
    products = [run["browser_name"] for run in runs]
    summaries = {
        product: load_summary(cache / f"summary-{product}.json")
        for product in products
    }
    compare_runs, compare_summaries = load_compare(
        cache, resolve_full_revision(runs[0]) if runs else None
    )

    results_dir = Path(args.results)
    result_files = runner_result_files(results_dir)
    if not result_files:
        raise ToolError(f"{results_dir} 下没有 *.json 结果文件")
    out_md = Path(args.out)
    if out_md.suffix == ".json":
        raise ToolError(
            "--out 需为 .md 路径（同名 .json 会作为数据输出，避免自覆写）"
        )

    universe = build_universe(summaries)
    sliced_index = build_sliced_totals(summaries)
    zw_merged, suspicious, multi_suite = merge_zw_results(
        result_files, args.env_marker
    )

    def account(group: dict, den_files: int, den_subtests: int, zw: dict) -> None:
        """单条 ZW 结果的分子分母记账；den_files 为该结果覆盖的清单路径数。"""
        group["den_files"] += den_files
        group["covered_files"] += den_files
        group["full_pass_files"] += den_files if zw["full_pass"] else 0
        group["den_subtests"] += den_subtests
        group["zw_passes"] += zw["passes"]
        group["zw_env_fails"] += zw["env_fails"]

    groups: dict[str, dict] = defaultdict(
        lambda: {key: 0 for key in COVERAGE_GROUP_KEYS}
    )
    covered: set[str] = set()
    zw_only = 0
    conflict_files = 0
    rt = {k: 0 for k in ("covered_files", "passed_files", "failed_files",
                         "strict_credible_files", "near_solid_passed_files", "zw_only_files")}
    rt_topdirs: dict[str, dict[str, int]] = defaultdict(
        lambda: {"covered": 0, "passed": 0, "strict_credible": 0, "failed": 0}
    )
    runner_names = set(zw_merged)
    for name, zw in zw_merged.items():
        if zw.get("conflict"):
            conflict_files += 1
            continue
        is_reftest = bool(zw.get("is_reftest"))
        target = resolve_to_universe(
            name, universe, None if is_reftest else sliced_index, runner_names
        )
        if target is None:
            zw_only += 1
            if is_reftest:
                rt["zw_only_files"] += 1
            continue
        group = groups[group_key(target)]
        if target in universe:
            covered.add(target)
            # ZW 语料 pin 与浏览器 run 存在 revision 漂移：上游加子测试时以
            # ZW 实际执行数修正分母（浏览器侧 [0,0] 的 skip 文件同理）。
            account(group, 1, max(universe[target], zw["total"]), zw)
        else:
            # 分片组兜底：整文件结果入分子记一次，其全部分片路径整体标记
            # 已覆盖（未覆盖循环不再重复计分母），文件分母维持分片路径数
            # 口径与既有快照可比。
            sliced = sliced_index[target]
            covered.update(sliced["paths"])
            account(group, len(sliced["paths"]), max(sliced["total"], zw["total"]), zw)
        if is_reftest:
            rt["covered_files"] += 1
            td_stat = rt_topdirs[topdir(target)]
            td_stat["covered"] += 1
            if zw["full_pass"]:
                rt["passed_files"] += 1
                td_stat["passed"] += 1
                if zw.get("test_near_solid"):
                    rt["near_solid_passed_files"] += 1
                elif zw.get("strict_passed", True):
                    rt["strict_credible_files"] += 1
                    td_stat["strict_credible"] += 1
            else:
                rt["failed_files"] += 1
                td_stat["failed"] += 1
    # 未覆盖路径：记 0 分子，分母照计——这就是缺口地图的主体。
    for path, browser_total in universe.items():
        if path in covered:
            continue
        group = groups[group_key(path)]
        group["den_files"] += 1
        group["den_subtests"] += browser_total

    den_files = len(universe)
    den_zero = sum(1 for total in universe.values() if total == 0)
    den_subtests = sum(g["den_subtests"] for g in groups.values())
    zw_passes = sum(g["zw_passes"] for g in groups.values())
    totals = {
        "den_files": den_files,
        "covered_files": len(covered),
        "uncovered_files": den_files - len(covered),
        "zw_full_pass_files": sum(g["full_pass_files"] for g in groups.values()),
        "den_subtests": den_subtests,
        "zw_passes": zw_passes,
        "pass_rate": round(zw_passes / den_subtests, 4) if den_subtests else 0.0,
        "coverage_file_rate": round(len(covered) / den_files, 4) if den_files else 0.0,
        "conflict_files": conflict_files,
    }
    reftest_summary = {
        **rt,
        "universe_zero_subtest_files": den_zero,
        "pass_rate": round(rt["passed_files"] / rt["covered_files"], 4) if rt["covered_files"] else 0.0,
        "universe_pass_rate": round(rt["passed_files"] / den_zero, 4) if den_zero else 0.0,
        "topdirs": dict(sorted(rt_topdirs.items())),
    }

    metrics_v2 = compute_dual_metrics(summaries, zw_merged, sliced_index, conflict_files)
    reftest_audit = None
    audit_path = getattr(args, "reftest_audit", "")
    if audit_path:
        try:
            reftest_audit = json.loads(Path(audit_path).read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError, UnicodeDecodeError) as error:
            raise ToolError(f"读取 reftest 审计失败 {audit_path}: {error}") from error
    strict_subtests = None
    raw_path = getattr(args, "browser_raw", "")
    wptfyi_raw = list(getattr(args, "wptfyi_raw", []) or [])
    if raw_path or wptfyi_raw:
        raw = load_browser_raw(Path(raw_path)) if raw_path else {}
        for spec in wptfyi_raw:
            product, sep, report = spec.partition("=")
            if not sep or not product.strip() or not report.strip():
                raise ToolError("--wptfyi-raw 需为 product=report.json")
            raw.update(load_wptfyi_report(Path(report), product.strip()))
        zw_subs, _conflicts = load_zw_subtests(Path(args.results))
        strict_subtests = strict_subtest_metrics(zw_subs, raw, args.env_marker)
        metrics_v2["strict_subtest_comparison"] = {
            "available": True, "source": strict_subtests["source"],
            "counts": strict_subtests["counts"],
        }
    out_md.parent.mkdir(parents=True, exist_ok=True)
    regressions = (
        [] if args.no_guard else guard_against_previous(out_md, groups)
    )
    out_md.write_text(
        render_coverage_markdown(
            runs, totals, dict(groups),
            browser_totals({**summaries, **compare_summaries}),
            zw_files=len(zw_merged), suspicious=suspicious,
            multi_suite=multi_suite, zw_only=zw_only,
            compare_runs=compare_runs, regressions=regressions,
            reftest=reftest_summary, metrics_v2=metrics_v2,
            reftest_audit=reftest_audit, strict_subtests=strict_subtests,
        ),
        encoding="utf-8",
    )
    out_json = out_md.with_suffix(".json")
    out_json.write_text(
        json.dumps(
            {
                "meta": {
                    **build_meta(runs, compare_runs),
                    "denominator": (
                        "三家 summary 并集路径；子测试分母=三家 c[1] 最大值，"
                        "ZeroWeb 跑过的文件取 max(浏览器, ZW 实际子测试数)"
                    ),
                },
                "totals": totals,
                "metrics_v2": metrics_v2,
                "reftest": reftest_summary,
                "reftest_audit": reftest_audit,
                "strict_subtests": strict_subtests,
                "browsers": browser_totals({**summaries, **compare_summaries}),
                "groups": dict(groups),
                "zw_only_files": zw_only,
                "suspicious_files": suspicious,
                "conflict_files": conflict_files,
                "multi_suite_files": multi_suite,
            },
            ensure_ascii=False,
            indent=1,
        ),
        encoding="utf-8",
    )
    if regressions:
        for item in regressions:
            print(f"::error::coverage 环比回归，本次快照不回写 main：{item}")
        print(
            f"错误: 环比护栏命中 {len(regressions)} 项回归，输出已写入但以 "
            f"退出码 {GUARD_EXIT} 终止；确认语料/分片完整性，如属预期可用 "
            "--no-guard 重出快照",
            file=sys.stderr,
        )
        raise SystemExit(GUARD_EXIT)
    print(f"报告: {out_md}\n数据: {out_json}")
    print(
        f"全量 {den_files} 文件 / {den_subtests} 子测试；ZW 覆盖 "
        f"{len(covered)} 文件，通过 {zw_passes} 子测试"
        f"（{totals['pass_rate'] * 100:.2f}%）"
    )


def render_coverage_markdown(
    runs: list[dict],
    totals: dict,
    groups: dict[str, dict],
    browsers: dict[str, dict],
    zw_files: int,
    suspicious: int,
    multi_suite: int,
    zw_only: int,
    compare_runs: list[dict] | None = None,
    regressions: list[str] | None = None,
    reftest: dict | None = None,
    metrics_v2: dict | None = None,
    reftest_audit: dict | None = None,
    strict_subtests: dict | None = None,
) -> str:
    def pct(rate: float) -> str:
        return f"{rate * 100:.2f}%"

    lines: list[str] = []
    lines.append("# ZeroWeb 全量 WPT 对账")
    lines.append("")
    lines.append(f"生成时间：{datetime.now(timezone.utc).isoformat(timespec='seconds')}")
    if regressions:
        lines.append("")
        lines.append(
            "> **⚠️ 环比回归警报：本次运行较上一份快照存在 topdir 通过数大幅"
            "下跌，快照只入 artifact 不回写 main。**"
        )
        for item in regressions:
            lines.append(f"> - {item}")
    lines.append("")
    lines.append("## 口径")
    lines.append("")
    lines.append("- 分母：wpt.fyi aligned stable run 三家 summary 的并集路径"
                 "（上游全量测试面），子测试分母取三家 `c[1]` 最大值；ZeroWeb"
                 " 跑到的文件用 max(浏览器, ZW 实际) 修正。")
    for run in runs:
        lines.append(
            f"  - {run['browser_name']} {run['browser_version']} @ {run['revision']}"
            f"（{run['created_at']}）"
        )
    lines.append("- 分子：ZeroWeb 实跑 `--json` 结果的 Pass 子测试数；未覆盖路径"
                 "记 0（不强行跑）。同一文件被多个套件跑到取最完整一次，不双记。")
    lines.append("- 分片收录路径（超大文件被 wpt.fyi 按 `?N-M` 分片，整文件路径"
                 "不在清单）：ZeroWeb 整文件结果按分片组归组入分子记一次，分母"
                 "取三家各自分片合计的最大值；文件分母仍按分片路径数计数。")
    lines.append("- 缺口分解：未覆盖子测试（扩语料导入）与已覆盖的失败子测试"
                 "（修引擎）分开看；失败中命中环境受限标记（zw-static-corpus）"
                 "的部分是语料边界，单列不计引擎缺口。")
    if metrics_v2:
        lines.append("")
        lines.append("## 双口径指标")
        lines.append("")
        lines.append("| 范围 | 覆盖/分母文件 | 子测 P/N | 加权通过率 |")
        lines.append("|---|---:|---:|---:|")
        labels = {
            "all": "全量", "no_encoding": "去 encoding",
            "no_test262": "去 test262", "double_excluded": "双排除",
            "html_dom_css": "HTML+DOM+CSS（一级同名）",
            "html": "HTML 一级", "dom": "DOM 一级", "css": "CSS 一级",
        }
        for scope in METRIC_SCOPES:
            item = metrics_v2["scopes"][scope]
            lines.append(
                f"| {labels.get(scope, scope)} | {item['covered_files']}/{item['den_files']} | "
                f"{item['zw_passes']}/{item['den_subtests']} | {pct(item['pass_rate'])} |"
            )
        lines.append("")
        lines.append("- 状态分解：" + "，".join(
            f"{k}={v}" for k, v in metrics_v2["status_breakdown"].items()))
        lines.append(f"- 环境受限子测：{metrics_v2['env_limited_subtests']}；"
                     f"冲突待复跑文件：{metrics_v2['conflict_files']}")
        lines.append("- 严格子测交集：" + (
            "已计算" if metrics_v2["strict_subtest_comparison"]["available"]
            else "不可计算（" + metrics_v2["strict_subtest_comparison"]["reason"] + "）"))
        if strict_subtests:
            lines.append("- 严格子测计数：" + "，".join(
                f"{k}={v}" for k, v in strict_subtests["counts"].items()))
    if reftest_audit:
        lines.append("")
        lines.append("## Reftest 六片审计")
        lines.append("")
        lines.append(f"- 完整/可发布：`{reftest_audit.get('complete')}` / "
                     f"`{reftest_audit.get('publishable')}`；缺片：`{reftest_audit.get('missing_shards')}`")
        ledger = reftest_audit.get("ledger") or {}
        lines.append("- 账本：" + "，".join(f"{k}={v}" for k, v in ledger.items()))
        diags = reftest_audit.get("diagnostics") or []
        if diags:
            lines.append(f"- 诊断 {len(diags)} 条：" + "; ".join(
                f"{d.get('shard')}:{d.get('reason')}" for d in diags[:10]))
    if reftest and reftest.get("covered_files", 0) > 0:
        lines.append(
            "- reftest 渲染面：reftest 文件在 wpt.fyi 无子测试数（`c=[0,0]`），"
            "纳入文件级覆盖与全过计数并在下方单列渲染面汇总，不改变 testharness "
            "子测试分母与子测试通过率。"
        )
    else:
        lines.append("- reftest 渲染面不在本口径（浏览器侧 reftest 文件无子测试数"
                     " `c=[0,0]`）；本表只覆盖 testharness 子测试面。")
    lines.append(
        f"- ZeroWeb 侧 {zw_files} 条结果：可疑条目 {suspicious} 条（空 subtests/"
        "伪 case/同名重复）不参与记账；跨套件重复 "
        f"{multi_suite} 条取最完整一次；{zw_only} 条在浏览器清单无对应路径"
        "（上游改名/删除），不进分子分母。"
    )
    lines.append("")
    lines.append("## 总量")
    lines.append("")
    lines.append("| 指标 | 数值 |")
    lines.append("|---|---:|")
    lines.append(f"| 全量文件分母 | {totals['den_files']} |")
    lines.append(
        f"| ZeroWeb 覆盖文件 | {totals['covered_files']}"
        f"（{pct(totals['coverage_file_rate'])}） |"
    )
    lines.append(
        f"| ZeroWeb 全过文件 | {totals['zw_full_pass_files']}"
        f"（占分母 {pct(totals['zw_full_pass_files'] / totals['den_files'])
                      if totals['den_files'] else 'n/a'}） |"
    )
    lines.append(f"| 全量子测试分母 | {totals['den_subtests']} |")
    lines.append(f"| ZeroWeb 通过子测试 | {totals['zw_passes']} |")
    lines.append(f"| **全量 WPT 子测试通过率** | **{pct(totals['pass_rate'])}** |")
    lines.append("")
    lines.append("浏览器对照（各自全量文件集，跨家分母不同，仅作参照）：")
    lines.append("")
    lines.append("| 浏览器 | 全过文件 | 文件分母 | 子测试通过 | 子测试分母 | 子测试通过率 |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    for product in sorted(browsers):
        b = browsers[product]
        lines.append(
            f"| {product} | {b['full_pass_files']} | {b['den_files']} "
            f"| {b['subtest_passes']} | {b['den_subtests']} "
            f"| {pct(b['pass_rate'])} |"
        )
    if compare_runs:
        revs = "、".join(
            f"{r['browser_name']} {r['browser_version']} @ {r['revision']}"
            f"（{r['created_at']}）"
            for r in compare_runs
        )
        lines.append("")
        lines.append(
            f"对照列口径：{revs}——非 aligned stable（无 stable 频道，revision "
            "不与三家对齐），不进分母，仅作参照。"
        )
    lines.append("")

    if reftest and reftest.get("covered_files", 0) > 0:
        lines.extend([
            "## Reftest 渲染面", "", "| 指标 | 数值 |", "|---|---:|",
            f"| wpt.fyi `c=[0,0]` 单状态/reftest 文件分母 | {reftest['universe_zero_subtest_files']} |",
            f"| ZeroWeb 覆盖 reftest 文件 | {reftest['covered_files']}（清单外 {reftest['zw_only_files']}） |",
            f"| ZeroWeb 通过 reftest 文件 | {reftest['passed_files']}（覆盖内 {pct(reftest['pass_rate'])} / 占 `c=[0,0]` 分母 {pct(reftest['universe_pass_rate'])}） |",
            f"| DC-14 严格可信通过（≤strict 且非近纯色） | {reftest['strict_credible_files']} |",
            f"| 近纯色可疑通过（须审计） | {reftest['near_solid_passed_files']} |",
            f"| 失败 reftest 文件 | {reftest['failed_files']} |", "",
        ])
        if reftest.get("topdirs"):
            lines.extend(["| 目录 | 覆盖 | 通过 | 严格可信 | 失败 | 通过率 |", "|---|---:|---:|---:|---:|---:|"])
            for td, s in sorted(reftest["topdirs"].items(), key=lambda kv: (-kv[1]["covered"], kv[0])):
                rate = s["passed"] / s["covered"] if s["covered"] else 0.0
                lines.append(f"| {td} | {s['covered']} | {s['passed']} | {s['strict_credible']} | {s['failed']} | {pct(rate)} |")
            lines.append("")

    tops = aggregate_groups_to_topdir(groups)
    lines.append("## 分目录（topdir，按子测试分母降序）")
    lines.append("")
    lines.append(
        "| 目录 | 分母文件 | 覆盖文件 | 全过 | 分母子测试 | 通过"
        " | 未覆盖子测试 | 通过率 |"
    )
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|")
    for td in sorted(tops, key=lambda t: -tops[t]["den_subtests"]):
        s = tops[td]
        uncovered = s["den_subtests"] - s["zw_passes"]
        rate = s["zw_passes"] / s["den_subtests"] if s["den_subtests"] else 0.0
        lines.append(
            f"| {td} | {s['den_files']} | {s['covered_files']} "
            f"| {s['full_pass_files']} | {s['den_subtests']} | {s['zw_passes']} "
            f"| {uncovered} | {pct(rate)} |"
        )
    lines.append("")

    lines.append("## 缺口 top 30（二级目录，按未覆盖子测试数降序）")
    lines.append("")
    lines.append("| 目录 | 分母子测试 | 通过 | 未覆盖 | 环境受限失败 | 覆盖文件 |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    ranked = sorted(
        groups.items(),
        key=lambda kv: -(kv[1]["den_subtests"] - kv[1]["zw_passes"]),
    )
    for key, s in ranked[:30]:
        lines.append(
            f"| {key} | {s['den_subtests']} | {s['zw_passes']} "
            f"| {s['den_subtests'] - s['zw_passes']} | {s['zw_env_fails']} "
            f"| {s['covered_files']}/{s['den_files']} |"
        )
    lines.append("")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# self-test
# ---------------------------------------------------------------------------


def run_self_test() -> None:
    """合成数据离线自测：走真实 load_zw_results 加载侧 + 分类与解码，不联网。"""
    ok_entry = {"s": "O", "c": [2, 2]}
    fail_entry = {"s": "F", "c": [1, 2]}
    skip_entry = {"s": "S", "c": [0, 0]}
    reftest_ok = {"s": "P", "c": [0, 0]}
    summaries = {
        "chrome": {
            "/a/one.html": ok_entry,
            "/b/two.html": ok_entry,
            "/c/three.html": ok_entry,
            "/d/four.html": fail_entry,
            "/e/five.html": fail_entry,
            "/f/six.html": reftest_ok,
            "/env/marker.html": ok_entry,
            "/k/ten.any.html": ok_entry,
            "/m/eleven.any.js": skip_entry,  # 三家都只有 S 占位 → exact 兜底
        },
        "firefox": {
            "/a/one.html": ok_entry,
            "/b/two.html": ok_entry,
            "/c/three.html": fail_entry,
            "/d/four.html": fail_entry,
            "/e/five.html": {"s": "F", "c": [0, 3]},
            "/f/six.html": reftest_ok,
            "/env/marker.html": ok_entry,
            "/g/seven.html": ok_entry,  # 仅 firefox 有 → 不影响 zw 侧交集
            "/k/ten.any.html": ok_entry,
            "/m/eleven.any.js": skip_entry,
        },
        "safari": {
            "/a/one.html": ok_entry,
            "/b/two.html": ok_entry,
            "/c/three.html": ok_entry,
            "/d/four.html": fail_entry,
            "/e/five.html": fail_entry,
            "/f/six.html": reftest_ok,
            "/env/marker.html": ok_entry,
            "/k/ten.any.html": ok_entry,
            # safari 另有 .any.worker.html FAIL——验证不会误取非首选变体
            "/k/ten.any.worker.html": fail_entry,
            "/m/eleven.any.js": skip_entry,
        },
    }

    with tempfile.TemporaryDirectory() as tmp:
        results = Path(tmp) / "suite.json"
        results.write_text(
            json.dumps(
                [
                    [
                        "a/one.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Pass", "message": None},
                        ],
                    ],
                    # 真实失败（非标记）→ gap_core
                    ["b/two.html", [{"name": "t1", "status": "Fail", "message": "assert"}]],
                    # 中性 NotRun → gap_partial（chrome/safari OK）
                    [
                        "c/three.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "NotRun", "message": None},
                        ],
                    ],
                    # ZW 全过、三家 FAIL → zw_strong
                    [
                        "d/four.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Pass", "message": None},
                        ],
                    ],
                    # 三家都未全过、ZW 挂 → both_fail
                    ["e/five.html", [{"name": "t1", "status": "Fail", "message": "assert"}]],
                    # reftest P 算全过 → both_pass
                    ["f/six.html", [{"name": "t1", "status": "Pass", "message": None}]],
                    # 浏览器侧全缺 → coverage_missing
                    ["h/eight.html", [{"name": "t1", "status": "Pass", "message": None}]],
                    # 空 subtests → 可疑
                    ["i/nine.html", []],
                    # runner 伪 case（目录名无扩展名）→ 可疑
                    [
                        "compression/",
                        [{"name": "load", "status": "Fail", "message": "boom"}],
                    ],
                    # .js 源名 → window 变体解析（.any.html 三家齐）→ both_pass
                    [
                        "k/ten.any.js",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Pass", "message": None},
                        ],
                    ],
                    # 三家只有 S 占位、无变体 → exact 兜底；S 按未全过 → zw_strong
                    ["m/eleven.any.js", [{"name": "t1", "status": "Pass", "message": None}]],
                    # 失败全命中环境标记 → zw_env_limited（尽管三家全过）
                    [
                        "env/marker.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {
                                "name": "t2",
                                "status": "Fail",
                                "message": "zw-static-corpus: no server",
                            },
                        ],
                    ],
                ]
            )
        )
        zw_files = load_zw_results(results, DEFAULT_ENV_MARKERS)

    result = classify(zw_files, summaries)
    assert sorted(i["path"] for i in result["buckets"]["both_pass"]) == [
        "/a/one.html",
        "/f/six.html",
        "/k/ten.any.js",
    ], result["buckets"]
    assert [i["path"] for i in result["buckets"]["gap_core"]] == ["/b/two.html"]
    assert [i["path"] for i in result["buckets"]["gap_partial"]] == ["/c/three.html"]
    assert sorted(i["path"] for i in result["buckets"]["zw_strong"]) == [
        "/d/four.html",
        "/m/eleven.any.js",
    ], result["buckets"]
    assert [i["path"] for i in result["buckets"]["both_fail"]] == ["/e/five.html"]
    assert [i["path"] for i in result["buckets"]["zw_env_limited"]] == [
        "/env/marker.html"
    ]
    assert result["coverage_missing"] == 1
    assert result["skipped_suspicious"] == 2  # 空 subtests + 伪 case
    assert result["variant_resolved"] == 1
    # 变体解析取 window scope：三家比对的都是 .any.html，不是 safari 独有的
    # .any.worker.html（那里是 FAIL，若误取会翻成 gap）。
    ten = next(i for i in result["buckets"]["both_pass"] if i["path"] == "/k/ten.any.js")
    assert all(entry == [2, 2] for entry in ten["browsers"].values()), ten

    # 分目录聚合
    stats = aggregate(result["buckets"], lambda i: topdir(i["path"]))
    assert stats["a"]["intersection"] == 1
    assert stats["a"]["both_pass"] == 1
    assert not any(stats["a"][k] for k in BUCKET_KEYS if k != "both_pass")
    assert stats["b"]["gap_core"] == 1
    assert stats["env"]["zw_env_limited"] == 1
    assert "g" not in stats  # 仅浏览器侧存在的路径不进聚合

    # 明文与 gzip 两种 summary 编码；深度形状校验拦下限流/错误页 JSON
    assert decode_summary(b'{"a": {"s": "O", "c": [1, 1]}}') == {
        "a": {"s": "O", "c": [1, 1]}
    }
    assert decode_summary(gzip.compress(b'{"a": {"s": "O", "c": [1, 1]}}')) == {
        "a": {"s": "O", "c": [1, 1]}
    }
    for bad in (b'{"message": "rate limited"}', b'{}', b'{"a": {"s": "O"}}',
                b'{"a": {"s": "O", "c": [1]}}'):
        try:
            decode_summary(bad)
            raise AssertionError(f"非法 summary 未被拦截: {bad!r}")
        except ToolError:
            pass

    # 加载侧：同名多 scope 的重复 case 标可疑，不静默覆盖
    with tempfile.TemporaryDirectory() as tmp:
        dup = Path(tmp) / "dup.json"
        dup.write_text(
            json.dumps(
                [
                    ["x/one.any.js", [{"name": "a", "status": "Pass", "message": None}]],
                    ["x/one.any.js", [{"name": "b", "status": "Fail", "message": None}]],
                ]
            )
        )
        loaded = load_zw_results(dup, DEFAULT_ENV_MARKERS)
        assert loaded["/x/one.any.js"]["suspicious"] is True

    # 加载侧：失败信息全命中环境标记 → env_limited；混合真实失败则不标记
    with tempfile.TemporaryDirectory() as tmp:
        envcase = Path(tmp) / "env.json"
        envcase.write_text(
            json.dumps(
                [
                    [
                        "y/marker.html",
                        [
                            {
                                "name": "a",
                                "status": "Fail",
                                "message": "zw-static-corpus: no server",
                            },
                            {
                                "name": "b",
                                "status": "Fail",
                                "message": "assert_true failed",
                            },
                        ],
                    ],
                    [
                        "y/pure.html",
                        [
                            {
                                "name": "a",
                                "status": "Fail",
                                "message": "zw-static-corpus: no server",
                            }
                        ],
                    ],
                ]
            )
        )
        loaded = load_zw_results(envcase, DEFAULT_ENV_MARKERS)
        assert loaded["/y/marker.html"]["env_limited"] is False
        assert loaded["/y/pure.html"]["env_limited"] is True

    # 加载侧：畸形子测试条目直接报错，不静默计 Fail
    with tempfile.TemporaryDirectory() as tmp:
        malformed = Path(tmp) / "bad.json"
        malformed.write_text(
            json.dumps([["z/one.html", ["not-a-dict"]]])
        )
        try:
            load_zw_results(malformed, DEFAULT_ENV_MARKERS)
            raise AssertionError("畸形子测试未被拦截")
        except ToolError:
            pass

    # 加载侧：空文件（套件崩在产出 JSON 前）按未跑同态返回空集，不报错
    with tempfile.TemporaryDirectory() as tmp:
        blank = Path(tmp) / "blank.json"
        blank.write_text("")
        assert load_zw_results(blank, DEFAULT_ENV_MARKERS) == {}

    # 空环境标记在 gap 入口被拒绝（空子串会命中一切失败信息）
    with tempfile.TemporaryDirectory() as tmp:
        empty = Path(tmp)
        try:
            cmd_gap(
                argparse.Namespace(
                    cache=str(empty),
                    results=str(empty),
                    out=str(empty / "o.md"),
                    env_marker=[""],
                )
            )
            raise AssertionError("空 --env-marker 未被拒绝")
        except ToolError as error:
            assert "--env-marker" in error.message, error.message

    # coverage：合成缓存 + 结果，端到端对账数字断言
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        cache = root / "cache"
        cache.mkdir()
        cov_entry = {"s": "O", "c": [2, 2]}
        summaries = {
            "chrome": {
                "/a/one.html": cov_entry,
                "/b/two.html": {"s": "S", "c": [0, 0]},  # 全 skip
                "/c/three.html": {"s": "F", "c": [1, 3]},  # 仅 chrome 有
                "/k/ten.any.js": {"s": "S", "c": [0, 0]},  # S 占位源名
                "/d/four.html": {"s": "F", "c": [1, 2]},
                "/env/marker.html": cov_entry,
            },
            "firefox": {
                "/a/one.html": cov_entry,
                "/b/two.html": {"s": "S", "c": [0, 0]},
                "/k/ten.any.js": {"s": "S", "c": [0, 0]},
                # firefox 对同一文件收录了更多子测试 → 分母取三家最大
                "/d/four.html": {"s": "F", "c": [1, 4]},
                "/env/marker.html": cov_entry,
            },
            "safari": {
                "/a/one.html": cov_entry,
                "/b/two.html": {"s": "S", "c": [0, 0]},
                "/k/ten.any.js": {"s": "S", "c": [0, 0]},
                "/d/four.html": {"s": "F", "c": [1, 2]},
                "/env/marker.html": cov_entry,
            },
        }
        for product, summary in summaries.items():
            (cache / f"summary-{product}.json").write_text(json.dumps(summary))
        (cache / "runs.json").write_text(
            json.dumps(
                [
                    {
                        "browser_name": product,
                        "browser_version": "1",
                        "revision": "a" * 40,
                        "created_at": "2026-10-26T00:00:00+00:00",
                        "results_url": "https://example.invalid/x",
                    }
                    for product in summaries
                ]
            )
        )
        # 对照产品（ladybird）：只进 browsers 对照表，不进分母
        (cache / "summary-ladybird.json").write_text(
            json.dumps(
                {
                    "/a/one.html": cov_entry,
                    "/l/lvn.html": {"s": "F", "c": [1, 5]},  # 仅 ladybird 有
                }
            )
        )
        (cache / "compare-runs.json").write_text(
            json.dumps(
                [
                    {
                        "browser_name": "ladybird",
                        "browser_version": "1.0-test",
                        "revision": "a" * 40,
                        "created_at": "2026-10-27T00:00:00+00:00",
                        "results_url": "https://example.invalid/y",
                    }
                ]
            )
        )
        results = root / "results"
        results.mkdir()
        # 基础设施 JSON（reftest 计划/审计/meta/lock）不得被当作 runner 结果
        (results / "reftest-plan.json").write_text(json.dumps({"cases": []}))
        (results / "reftest-audit.json").write_text(json.dumps({"complete": True}))
        (results / "reftest-upstream-shard-1.meta.json").write_text(json.dumps({"shard": 1}))
        # suite-a：a/one 全过、b/two 补全 skip 分母、d/four 部分过（带 env 失败）
        (results / "suite-a.json").write_text(
            json.dumps(
                [
                    ["a/one.html", [{"name": "t", "status": "Pass", "message": None}]],
                    # 浏览器全 skip c=[0,0] → 分母修正为 ZW 实际 2
                    [
                        "b/two.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Pass", "message": None},
                        ],
                    ],
                    # firefox total=4 → 分母取 max(4, 3)=4；1P+1F+1env 失败
                    [
                        "d/four.html",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Fail", "message": "assert"},
                            {
                                "name": "t3",
                                "status": "Fail",
                                "message": "zw-static-corpus: no server",
                            },
                        ],
                    ],
                ]
            )
        )
        # suite-b：跨套件重复跑 a/one（更差成绩，不覆盖）；变体 exact 兜底；
        # 清单外路径；可疑伪 case
        (results / "suite-b.json").write_text(
            json.dumps(
                [
                    # 同文件跨套件 → 取 (total, passes) 最大，这条更差被丢弃
                    ["a/one.html", [{"name": "t", "status": "Pass", "message": None}]],
                    # .any.js 源名，三家只有 S 占位且无变体 → exact 命中
                    [
                        "k/ten.any.js",
                        [
                            {"name": "t1", "status": "Pass", "message": None},
                            {"name": "t2", "status": "Pass", "message": None},
                        ],
                    ],
                    # 清单外 → zw_only
                    ["z/nine.html", [{"name": "t", "status": "Pass", "message": None}]],
                    # 伪 case → suspicious
                    [
                        "c/",
                        [{"name": "load", "status": "Fail", "message": "boom"}],
                    ],
                ]
            )
        )
        out = root / "cov.md"
        cmd_coverage(
            argparse.Namespace(
                cache=str(cache),
                results=str(results),
                out=str(out),
                env_marker=list(DEFAULT_ENV_MARKERS),
                no_guard=False,
            )
        )
        data = json.loads(out.with_suffix(".json").read_text())
        # 清单 = chrome∪firefox∪safari：a,b,c,d,env,k 共 6 路径
        assert data["totals"]["den_files"] == 6, data["totals"]
        assert data["totals"]["covered_files"] == 4  # c/three、env/marker 未跑
        assert data["totals"]["uncovered_files"] == 2
        # 分母：a=2, b=max(0,2)=2, d=max(4,3)=4, env=2, k=max(0,2)=2, c=3 → 15
        assert data["totals"]["den_subtests"] == 15, data["totals"]
        # 分子：a=1, b=2, d=1, k=2 → 6
        assert data["totals"]["zw_passes"] == 6, data["totals"]
        assert data["totals"]["pass_rate"] == 0.4
        assert data["totals"]["zw_full_pass_files"] == 3  # a,b,k
        assert data["zw_only_files"] == 1
        assert data["suspicious_files"] == 1
        assert data["multi_suite_files"] == 1
        assert data["browsers"]["firefox"]["den_subtests"] == 8
        # 对照列：进 browsers 表（passes=3/total=7），但不进分母、进 meta
        assert data["browsers"]["ladybird"]["subtest_passes"] == 3
        assert data["browsers"]["ladybird"]["den_subtests"] == 7
        assert data["totals"]["den_files"] == 6  # /l/lvn.html 未混入清单
        assert data["meta"]["compare_runs"][0]["browser"] == "ladybird"
        mv = data["metrics_v2"]
        assert mv["scopes"]["all"]["den_subtests"] == 15, mv["scopes"]
        assert mv["scopes"]["all"]["zw_passes"] == 6
        assert mv["scopes"]["all"]["pass_rate"] == 0.4
        assert mv["status_breakdown"]["PASS"] == 6
        assert mv["status_breakdown"]["FAIL"] == 2
        assert mv["status_breakdown"]["UNKNOWN"] == 5
        assert mv["env_limited_subtests"] == 1
        assert mv["strict_subtest_comparison"]["available"] is False
        # 组粒度：a/one.html 顶层文件 → 组 "a"；env/marker.html → 组 "env"
        assert data["groups"]["a"]["zw_passes"] == 1
        assert data["groups"]["d"]["zw_env_fails"] == 1
        assert data["groups"]["c"]["covered_files"] == 0  # 未覆盖组
        assert "z" not in data["groups"]  # 清单外不进分组
        md = out.read_text()
        assert "全量 WPT 子测试通过率" in md and "40.00%" in md
        assert "对照列口径" in md and "ladybird" in md

    # coverage 入口同样拒绝空环境标记
    with tempfile.TemporaryDirectory() as tmp:
        empty = Path(tmp)
        try:
            cmd_coverage(
                argparse.Namespace(
                    cache=str(empty),
                    results=str(empty),
                    out=str(empty / "o.md"),
                    env_marker=[""],
                )
            )
            raise AssertionError("coverage 空 --env-marker 未被拒绝")
        except ToolError as error:
            assert "--env-marker" in error.message, error.message

    # 环比护栏：与同目录最近一份快照按 topdir 比对，跌幅越过双阈值才记回归
    with tempfile.TemporaryDirectory() as tmp:
        cov_dir = Path(tmp)
        group = lambda passes, den: {  # noqa: E731  测试辅助构造
            "den_files": 1, "covered_files": 1, "full_pass_files": 1,
            "den_subtests": den, "zw_passes": passes, "zw_env_fails": 0,
        }
        # 更早一份健康基线不应被取用（验证 sorted() 取最近一份）
        (cov_dir / "coverage-2026-10-27.json").write_text(json.dumps(
            {"groups": {"encoding/japanese": group(200, 10000)}}
        ))
        # 最近一份：encoding 9000P、dom 400P
        (cov_dir / "coverage-2026-10-28.json").write_text(json.dumps(
            {"groups": {
                "encoding/japanese": group(9000, 10000),
                "dom/x": group(400, 500),
            }}
        ))
        out = cov_dir / "coverage-2026-10-29.md"
        regressions = guard_against_previous(out, {
            "encoding/japanese": group(200, 10000),  # −8800，双阈值均越 → 回归
            "dom/x": group(380, 500),                # −20 < 1000 地板 → 放行
            "new/top": group(50, 100),               # 无基线 → 放行
        })
        assert len(regressions) == 1, regressions
        assert "encoding" in regressions[0] and "9000" in regressions[0]
        # 输出自身同名 .json 不算「既有」；目录无既有快照时护栏静默放行
        empty_dir = cov_dir / "fresh"
        empty_dir.mkdir()
        assert guard_against_previous(empty_dir / "coverage-2026-10-29.md", {}) == []
        (empty_dir / "coverage-2026-10-29.json").write_text("{}")
        assert guard_against_previous(
            empty_dir / "coverage-2026-10-29.md", {"a/b": group(1, 1)}
        ) == []
        # 语料 pin 变更时不与旧快照跨 pin 比较通过数
        pin_dir = cov_dir / "pin"
        pin_dir.mkdir()
        (pin_dir / "coverage-2026-10-28.json").write_text(json.dumps({
            "meta": {"corpus_revs": ["a" * 40]},
            "groups": {"encoding/japanese": group(9000, 10000)},
        }))
        assert guard_against_previous(
            pin_dir / "coverage-2026-10-29.md",
            {"encoding/japanese": group(200, 10000)},
        ) == []

    # WPT_REV 解析（合成脚本目录）
    with tempfile.TemporaryDirectory() as tmp:
        scripts = Path(tmp)
        (scripts / "demo.sh").write_text(
            'WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"\n'
        )
        goals = scripts / "goals"
        goals.mkdir()
        (goals / "lib.sh").write_text(
            'WPT_REV="04067ce9c7c2165e71ad7d0dde10a4c5cb394a83"\n'
        )
        rows = collect_wpt_revs(scripts)
        assert dict(rows) == {
            "demo.sh": "315976933870b34d6ea30e3f6643403edae678ba",
            "goals/lib.sh": "04067ce9c7c2165e71ad7d0dde10a4c5cb394a83",
        }, rows

    assert variant_candidates("/dom/idlharness.window.js?exclude=Node") == [
        "/dom/idlharness.window.html?exclude=Node",
    ]
    assert variant_candidates("/IndexedDB/structured-clone.any.js?1-20") == [
        "/IndexedDB/structured-clone.any.html?1-20",
        "/IndexedDB/structured-clone.any.worker.html?1-20",
    ]
    assert variant_candidates("/IndexedDB/structured-clone.any.worker.js?1-20") == [
        "/IndexedDB/structured-clone.any.worker.html?1-20",
    ]
    assert variant_candidates("/urlpattern/urlpattern.any.sharedworker.js") == [
        "/urlpattern/urlpattern.any.sharedworker.html",
    ]
    assert variant_candidates("/urlpattern/urlpattern.any.serviceworker.js") == [
        "/urlpattern/urlpattern.any.serviceworker.html",
    ]
    assert resolve_to_universe(
        "/url/a-element.html",
        {"/url/a-element.html?include=file": 100},
        {"/url/a-element.html": {"paths": ["/url/a-element.html?include=file"], "total": 100}},
    ) == "/url/a-element.html"
    assert resolve_to_universe(
        "/x/a.any.js", {"/x/a.any.html": 1, "/x/a.any.worker.html": 2}
    ) is None  # 同源多变体都在清单时不得择优选 window
    # 明确同时上报 .any.worker.js 时，源名有证据指 window 变体
    assert resolve_to_universe(
        "/x/a.any.js",
        {"/x/a.any.html": 1, "/x/a.any.worker.html": 2},
        runner_names={"/x/a.any.js", "/x/a.any.worker.js"},
    ) == "/x/a.any.html"
    assert resolve_to_universe(
        "/x/a.any.js?1-10",
        {"/x/a.any.html?1-10": 1, "/x/a.any.worker.html?1-10": 2},
        runner_names={"/x/a.any.js?1-10", "/x/a.any.worker.js?1-10"},
    ) == "/x/a.any.html?1-10"
    # 分片组同样按显式 worker 腿把源名解析到 window 分片组
    sliced = {
        "/x/a.any.html": {"paths": ["/x/a.any.html?1-2"], "total": 10},
        "/x/a.any.worker.html": {"paths": ["/x/a.any.worker.html?1-2"], "total": 20},
    }
    assert resolve_to_universe(
        "/x/a.any.js", {}, sliced,
        runner_names={"/x/a.any.js", "/x/a.any.worker.js"},
    ) == "/x/a.any.html"
    assert resolve_to_universe(
        "/x/a.any.js", {}, sliced,
        runner_names={"/x/a.any.js"},
    ) is None  # 无显式 worker 腿仍不猜

    def _mk_zw(passes, total, status_counts):
        return {"passes": passes, "fails": total - passes, "neutral": 0,
                "total": total, "full_pass": passes == total, "suspicious": False,
                "env_fails": 0, "env_limited": False, "is_reftest": False,
                "status_counts": status_counts, "outcomes": {}, "conflict": False}

    dual_sum = {p: {
        "/encoding/e.html": {"s": "O", "c": [2, 2]},
        "/third_party/test262/t.html": {"s": "O", "c": [3, 3]},
        "/html/a.html": {"s": "O", "c": [1, 1]},
        "/dom/b.html": {"s": "O", "c": [1, 1]},
        "/css/c.html": {"s": "O", "c": [1, 1]},
    } for p in ("chrome", "firefox", "safari")}
    dual_zw = {
        "/encoding/e.html": _mk_zw(2, 2, {"Pass": 2}),
        "/html/a.html": _mk_zw(1, 1, {"Pass": 1}),
        "/dom/b.html": _mk_zw(0, 1, {"Timeout": 1}),
    }
    dm = compute_dual_metrics(dual_sum, dual_zw, {})
    assert (dm["scopes"]["all"]["zw_passes"], dm["scopes"]["all"]["den_subtests"]) == (3, 8)
    assert dm["scopes"]["no_encoding"]["den_subtests"] == 6
    assert dm["scopes"]["no_test262"]["den_subtests"] == 5
    assert dm["scopes"]["double_excluded"]["den_subtests"] == 3
    assert (dm["scopes"]["html_dom_css"]["zw_passes"],
            dm["scopes"]["html_dom_css"]["den_subtests"]) == (1, 3)
    assert dm["status_breakdown"]["TIMEOUT"] == 1
    assert dm["status_breakdown"]["UNKNOWN"] == 4

    # 多套件同 case 结果冲突 → 标记冲突待复跑，不择优
    with tempfile.TemporaryDirectory() as tmp:
        t = Path(tmp)
        a = t / "a.json"
        b = t / "b.json"
        a.write_text(json.dumps([["x/c.html", [{"name": "s", "status": "Pass", "message": None}]]]))
        b.write_text(json.dumps([["x/c.html", [{"name": "s", "status": "Fail", "message": None}]]]))
        merged, _susp, _multi = merge_zw_results([a, b], DEFAULT_ENV_MARKERS)
        assert merged["/x/c.html"]["conflict"] is True

    # reftest JSON：接入 coverage（抬升覆盖/全过文件，不污染子测试分母/分子）与 gap
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        cache, results = root / "cache", root / "results"
        cache.mkdir()
        results.mkdir()
        rt_entry = {"s": "P", "c": [0, 0]}
        rt_sum = {
            "/a/one.html": {"s": "O", "c": [2, 2]},
            "/css/r1.html": rt_entry, "/css/r2.html": rt_entry, "/css/r3.html": rt_entry,
            "/css/param.html?a": rt_entry, "/css/param.html?b": rt_entry,
        }
        reftest_summaries = {p: dict(rt_sum) for p in ("chrome", "firefox", "safari")}
        for p, s in reftest_summaries.items():
            (cache / f"summary-{p}.json").write_text(json.dumps(s))
        (cache / "runs.json").write_text(json.dumps([
            {"browser_name": p, "browser_version": "1", "revision": "c" * 40,
             "created_at": "2026-12-25T00:00:00+00:00", "results_url": "https://example.invalid/r"}
            for p in reftest_summaries
        ]))
        (results / "suite-th.json").write_text(json.dumps(
            [["a/one.html", [{"name": "t1", "status": "Pass", "message": None}]]]
        ))
        (results / "reftest-upstream.json").write_text(json.dumps({
            "kind": "reftest", "total": 4, "passed": 2, "failed": 2,
            "results": [
                {"id": "css/r1.html", "passed": True, "strict_passed": True, "test_near_solid": False},
                {"id": "css/r2.html", "passed": True, "strict_passed": True, "test_near_solid": True},
                {"id": "css/r3.html", "passed": False, "strict_passed": False, "test_near_solid": False},
                {"id": "css/only-local.html", "passed": True, "strict_passed": True, "test_near_solid": False},
                {"id": "css/param.html", "passed": True, "strict_passed": True, "test_near_solid": False},
            ],
        }))
        out = root / "cov-reftest.md"
        cmd_coverage(argparse.Namespace(
            cache=str(cache), results=str(results), out=str(out),
            env_marker=list(DEFAULT_ENV_MARKERS), no_guard=False,
        ))
        data = json.loads(out.with_suffix(".json").read_text())
        assert (data["totals"]["den_files"], data["totals"]["covered_files"],
                data["totals"]["zw_full_pass_files"]) == (6, 4, 3), data["totals"]
        assert (data["totals"]["den_subtests"], data["totals"]["zw_passes"],
                data["totals"]["pass_rate"]) == (2, 1, 0.5), data["totals"]
        rt = data["reftest"]
        assert (rt["universe_zero_subtest_files"], rt["covered_files"], rt["passed_files"],
                rt["strict_credible_files"], rt["near_solid_passed_files"],
                rt["failed_files"], rt["zw_only_files"]) == (5, 3, 2, 1, 1, 1, 2), rt
        assert "## Reftest 渲染面" in out.read_text()

        gap_res = classify(
            load_zw_results(results / "reftest-upstream.json", DEFAULT_ENV_MARKERS),
            reftest_summaries,
        )
        assert sorted(i["path"] for i in gap_res["buckets"]["both_pass"]) == ["/css/r1.html", "/css/r2.html"]
        assert [i["path"] for i in gap_res["buckets"]["gap_core"]] == ["/css/r3.html"]
        assert gap_res["coverage_missing"] == 2

        bad_rt = root / "bad-reftest.json"
        bad_rt.write_text(json.dumps({"kind": "reftest", "results": [{"id": "css/x.html"}]}))
        try:
            load_zw_results(bad_rt, DEFAULT_ENV_MARKERS)
            raise AssertionError("畸形 reftest 条目未被拦截")
        except ToolError:
            pass

    print("self-test: 全部通过")


# ---------------------------------------------------------------------------


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("revisions", help="打印语料 WPT_REV pin 台账")

    p_fetch = sub.add_parser("fetch", help="下载三浏览器 aligned stable summary 到缓存")
    p_fetch.add_argument("--cache", default=str(DEFAULT_CACHE))
    p_fetch.add_argument("--products", default=",".join(DEFAULT_PRODUCTS))
    p_fetch.add_argument("--refresh", action="store_true", help="忽略既有缓存强制刷新")
    p_fetch.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT)
    p_fetch.set_defaults(func=cmd_fetch)

    p_gap = sub.add_parser("gap", help="差距分析")
    p_gap.add_argument("--cache", default=str(DEFAULT_CACHE))
    p_gap.add_argument("--results", required=True, help="zero-wpt-runner --json 结果目录")
    p_gap.add_argument("--out", default="wptfyi-gap-report.md", help="输出 markdown 路径")
    p_gap.add_argument(
        "--env-marker",
        action="append",
        default=None,
        help="环境受限标记子串（可重复）；提供时替换默认集 "
        f"（默认 {','.join(DEFAULT_ENV_MARKERS)}）",
    )
    p_gap.set_defaults(func=cmd_gap)

    p_cov = sub.add_parser(
        "coverage", help="全量对账：ZW 实跑结果对照三家并集全量清单（未跑记 0）"
    )
    p_cov.add_argument("--cache", default=str(DEFAULT_CACHE))
    p_cov.add_argument("--results", required=True, help="zero-wpt-runner --json 结果目录")
    p_cov.add_argument("--out", default="wptfyi-coverage-report.md", help="输出 markdown 路径")
    p_cov.add_argument(
        "--env-marker",
        action="append",
        default=None,
        help="环境受限标记子串（可重复）；提供时替换默认集 "
        f"（默认 {','.join(DEFAULT_ENV_MARKERS)}）",
    )
    p_cov.add_argument("--reftest-audit", default="", help="reftest 六片审计 JSON 路径")
    p_cov.add_argument("--browser-raw", default="", help="同 SHA 逐子测名浏览器原始结果 JSON")
    p_cov.add_argument("--wptfyi-raw", action="append", default=[],
                       help="product=report.json，可重复；wpt.fyi 原始逐子测报告")
    p_cov.add_argument(
        "--no-guard",
        action="store_true",
        help="跳过环比回归护栏（确认下跌属预期后重出快照时使用）",
    )
    p_cov.set_defaults(func=cmd_coverage)

    sub.add_parser("self-test", help="离线自测")

    args = parser.parse_args()
    if args.command == "revisions":
        cmd_revisions(args)
    elif args.command == "fetch":
        cmd_fetch(args)
    elif args.command == "gap":
        if args.env_marker is None:
            args.env_marker = list(DEFAULT_ENV_MARKERS)
        cmd_gap(args)
    elif args.command == "coverage":
        if args.env_marker is None:
            args.env_marker = list(DEFAULT_ENV_MARKERS)
        cmd_coverage(args)
    else:
        run_self_test()


if __name__ == "__main__":
    try:
        main()
    except ToolError as error:
        print(f"错误: {error.message}", file=sys.stderr)
        raise SystemExit(1) from None
