#!/usr/bin/env python3
"""WPT WebDriver (pytest) 语料独立 harness —— 2026-12-30 立项。

`webdriver/tests`（wpt.fyi 全量清单 714 文件 / 10,712 子测）是 pytest 风格 Python
测试（`def test_*` + `tests.support.fixtures`），不在 testharness 通道能力内。本
脚本是该语料的独立执行入口，输出与 `zero-wpt-runner --json` 同形（
`[[case, [{name,status,message}...]], ...]`），直接进入 wptfyi_gap 覆盖对账。

组成：
- 语料：`tests/wpt-runner/scripts/fetch-webdriver-subset.sh` 拉 pin rev 的
  `webdriver/**` 与 `tools/webdriver/**`（WPT 自带 WebDriver 客户端）。
- 被测服务：`zero-webdriver`（apps/webdriver，W3C WebDriver classic 36 endpoint，
  每个 session 起独立 `zero-renderer` 子进程），`--webdriver-bin` 指定。
- 本地 HTTP 资源服务（stdlib）：静态 wpt-data 文件 + `/webdriver/tests/support/inline.py`
  （wptserve handler 语义），供测试 `inline()` / `url()` fixture 取页面。
- pytest 插件 `wptfyi_webdriver_plugin`：覆盖 `url` fixture 走 HTTP、记录逐项结果。

依赖（环境注入，CI 步骤安装，不进仓库）：pytest、pytest-asyncio、websockets（WPT
客户端 BiDi 模块 import 期需要）。`ZW_WD_PYTHONPATH` 可指向 `pip install --target`
目录。

子测映射：pytest nodeid `tests/classic/get_title/get.py::test_payload` →
case `/webdriver/tests/classic/get_title/get.py`，subtest `test_payload`；
wpt.fyi 的 `c=[pass,total]` 即该文件 pytest item 的 pass/total。

限制（首期）：仅 classic WebDriver 语料（`--suite classic`，清单 3,928 子测）；
BiDi 通道（6,709 子测）需要零 WebSocket BiDi 服务端，另行立项。HTTPS 不具备，
`url` fixture 统一降级 HTTP。
"""
import argparse
import json
import mimetypes
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent.parent
DEFAULT_WPT_DATA = REPO_ROOT / "tests/wpt-runner/wpt-data"
DEFAULT_WEBDRIVER_BIN = REPO_ROOT / "target/release/zero-webdriver"


def _free_port():
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


class _WptResourceHandler(BaseHTTPRequestHandler):
    """极简 wptserve 替身：静态文件 + inline.py handler。"""

    doc_root = None
    protocol_version = "HTTP/1.1"

    def log_message(self, *_args):
        pass

    def do_GET(self):
        self._serve(True)

    def do_HEAD(self):
        self._serve(False)

    def _send(self, status, body=b"", content_type=None):
        self.send_response(status)
        if content_type:
            self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        if body:
            self.wfile.write(body)

    def _serve(self, with_body):
        parsed = urlparse(self.path)
        path = parsed.path
        # wptserve `pipe=trickle(dN)`：按秒延迟响应，供慢资源/历史遍历等待测试。
        for pipe in parse_qs(parsed.query).get("pipe", []):
            if pipe.startswith("trickle(d") and pipe.endswith(")"):
                try:
                    delay = float(pipe[len("trickle(d"):-1])
                except ValueError:
                    break
                if delay > 0:
                    time.sleep(min(delay, 10.0))
                break
        if path == "/webdriver/tests/support/inline.py":
            qs = parse_qs(parsed.query)
            doc = qs.get("doc", [None])[0]
            if doc is None:
                self._send(404, b"Missing doc parameter in query", "text/plain")
                return
            mime = qs.get("mime", [None])[0]
            charset = qs.get("charset", [None])[0]
            ctype = mime or "text/html"
            if charset:
                ctype = "{0};charset={1}".format(ctype, charset)
            body = doc.encode("utf-8", "replace")
            self.send_response(200)
            self.send_header("X-XSS-Protection", "0")
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Connection", "close")
            self.end_headers()
            if with_body:
                self.wfile.write(body)
            return
        rel = os.path.normpath(path.lstrip("/"))
        if rel.startswith("..") or os.path.isabs(rel):
            self._send(404)
            return
        target = Path(self.doc_root) / rel
        if not target.is_file():
            self._send(404)
            return
        data = target.read_bytes()
        ctype = mimetypes.guess_type(str(target))[0] or "application/octet-stream"
        if target.suffix in (".html", ".htm", ".xht", ".xhtml"):
            ctype = "text/html"
        elif target.suffix == ".js":
            ctype = "text/javascript"
        elif target.suffix == ".css":
            ctype = "text/css"
        elif target.suffix == ".svg":
            ctype = "image/svg+xml"
        elif target.suffix == ".png":
            ctype = "image/png"
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        self.end_headers()
        if with_body:
            self.wfile.write(data)


def _wait_webdriver_ready(port, proc, timeout=30.0):
    url = "http://127.0.0.1:{0}/status".format(port)
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            return False
        try:
            with urllib.request.urlopen(url, timeout=1.0) as resp:
                data = json.loads(resp.read().decode("utf-8"))
                if data.get("value", {}).get("ready"):
                    return True
        except Exception:
            time.sleep(0.15)
    return False


def _write_wd_config(path, wd_port, http_port, wpt_data, webdriver_bin):
    config = {
        "host": "127.0.0.1",
        "port": wd_port,
        "capabilities": {},
        "timeout_multiplier": 1,
        "headless": True,
        "webdriver": {"binary": str(webdriver_bin), "args": []},
        "target_platform": "linux",
        "wptserve": {
            "browser_host": "web-platform.test",
            "domains": {
                "": {"": "web-platform.test", "www": "www.web-platform.test"},
                "alt": {"": "alt.localhost", "www": "www.alt.localhost"},
            },
            "ports": {"http": [http_port], "https": [http_port]},
            "doc_root": str(wpt_data),
        },
    }
    path.write_text(json.dumps(config), encoding="utf-8")


def _produce_report(results_path: Path):
    if not results_path.is_file():
        raise RuntimeError("pytest 未产出结果文件: {0}".format(results_path))
    data = json.loads(results_path.read_text(encoding="utf-8"))
    by_case = {}
    for item in data.get("items", []):
        nodeid = item.get("nodeid", "")
        if "::" not in nodeid:
            continue
        file_part, name = nodeid.split("::", 1)
        case = "/" + file_part.replace("\\", "/")
        if not case.startswith("/webdriver/"):
            case = "/webdriver/" + case.lstrip("/")
        by_case.setdefault(case, []).append(
            {"name": name, "status": item.get("status") or "Fail", "message": item.get("message") or ""}
        )
    for err in data.get("collect_errors", []):
        nodeid = err.get("nodeid", "")
        case = "/" + nodeid.split("::")[0].replace("\\", "/")
        if not case.startswith("/webdriver/"):
            case = "/webdriver/" + case.lstrip("/")
        by_case.setdefault(case, []).append(
            {"name": "collection", "status": "Fail", "message": err.get("message") or ""}
        )
    report = []
    for case in sorted(by_case):
        subs = sorted(by_case[case], key=lambda s: s["name"])
        report.append([case, subs])
    return report


def run_webdriver_suite(wpt_data: Path, webdriver_bin: Path, suite: str, filter_text):
    wpt_data = wpt_data.resolve()
    webdriver_bin = webdriver_bin.resolve()
    webdriver_dir = wpt_data / "webdriver"
    if not (webdriver_dir / "tests").is_dir():
        raise RuntimeError(
            "webdriver 语料缺失：{0}（先跑 tests/wpt-runner/scripts/fetch-webdriver-subset.sh）".format(
                webdriver_dir
            )
        )
    if suite == "all":
        suite_dirs = [webdriver_dir / "tests" / "classic"]
    else:
        suite_dirs = [webdriver_dir / "tests" / suite]

    http_port = _free_port()
    wd_port = _free_port()

    handler = type("Handler", (_WptResourceHandler,), {"doc_root": str(wpt_data)})
    server = ThreadingHTTPServer(("0.0.0.0", http_port), handler)
    server.daemon_threads = True
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    wd_env = os.environ.copy()
    wd_env.setdefault(
        "ZERO_HOST_MAP",
        "web-platform.test=127.0.0.1,www.web-platform.test=127.0.0.1",
    )
    wd_proc = subprocess.Popen(
        [str(webdriver_bin), "--port", str(wd_port)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=wd_env,
    )
    try:
        if not _wait_webdriver_ready(wd_port, wd_proc):
            raise RuntimeError("zero-webdriver 未就绪（{0}）".format(webdriver_bin))

        with tempfile.TemporaryDirectory(prefix="wptfyi-wd-") as tmp:
            tmp_path = Path(tmp)
            cfg_path = tmp_path / "wdspec-config.json"
            results_path = tmp_path / "results.json"
            _write_wd_config(cfg_path, wd_port, http_port, wpt_data, webdriver_bin)

            env = os.environ.copy()
            py_paths = []
            injected = env.get("ZW_WD_PYTHONPATH")
            if injected:
                py_paths.append(injected)
            py_paths += [
                str(wpt_data / "webdriver"),
                str(wpt_data / "tools" / "webdriver"),
                str(SCRIPT_DIR),
            ]
            if env.get("PYTHONPATH"):
                py_paths.append(env["PYTHONPATH"])
            env["PYTHONPATH"] = os.pathsep.join(py_paths)
            env["WDSPEC_CONFIG_FILE"] = str(cfg_path)
            env["ZW_WD_RESULTS"] = str(results_path)

            selected = []
            if filter_text:
                for suite_dir in suite_dirs:
                    for path in sorted(suite_dir.rglob("*.py")):
                        rel = path.relative_to(webdriver_dir).as_posix()
                        if filter_text in rel:
                            selected.append(str(path.relative_to(webdriver_dir)))
            pytest_args = [
                sys.executable,
                "-m",
                "pytest",
                "-q",
                "-o",
                "python_files=*.py",
                "-p",
                "wptfyi_webdriver_plugin",
                "-p",
                "no:cacheprovider",
                "--rootdir",
                ".",
            ]
            if selected:
                pytest_args += selected
            else:
                pytest_args += [str(d.relative_to(webdriver_dir)) for d in suite_dirs]
            proc = subprocess.run(
                pytest_args,
                cwd=str(webdriver_dir),
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
            )
            print(proc.stdout[-4000:], file=sys.stderr)
            return _produce_report(results_path)
    finally:
        try:
            wd_proc.terminate()
            wd_proc.wait(timeout=5)
        except Exception:
            try:
                wd_proc.kill()
            except Exception:
                pass
        server.shutdown()
        server.server_close()


def main(argv=None):
    parser = argparse.ArgumentParser(description="ZeroWeb WPT WebDriver (pytest) harness")
    parser.add_argument("filter", nargs="?", default="", help="路径子串过滤（同 runner filter）")
    parser.add_argument("--suite", default="classic", choices=["classic", "bidi", "all"])
    parser.add_argument("--wpt-data", default=str(DEFAULT_WPT_DATA))
    parser.add_argument("--webdriver-bin", default=str(DEFAULT_WEBDRIVER_BIN))
    parser.add_argument("--json", action="store_true", help="输出 zero-wpt-runner 同形 JSON")
    parser.add_argument("--out", default="", help="JSON 输出文件（缺省 stdout）")
    args = parser.parse_args(argv)

    report = run_webdriver_suite(
        Path(args.wpt_data), Path(args.webdriver_bin), args.suite, args.filter
    )
    payload = json.dumps(report, ensure_ascii=False)
    if args.out:
        Path(args.out).write_text(payload, encoding="utf-8")
    if args.json or not args.out:
        print(payload)
    return 0 if not any(s["status"] != "Pass" for _, subs in report for s in subs) else 1


if __name__ == "__main__":
    sys.exit(main())
