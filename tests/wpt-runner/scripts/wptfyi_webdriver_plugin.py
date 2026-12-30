"""pytest plugin for the ZeroWeb WebDriver corpus harness (wptfyi_webdriver.py).

职责（全部为 harness 环境层，不改任何上游测试断言）：
1. 覆盖 WPT `tests.support.fixtures.url` fixture：本机 harness 只提供明文 HTTP
   资源服务（ZeroWeb 网络栈无本地自签证书信任通道），把默认 `protocol="https"`
   映射到 HTTP 端口，保留 domain/subdomain/query/fragment 形状；测试显式断言
   `https:` 的少量案面会在导航/安全上下文断言处如实失败（不计通过）。
2. 逐 pytest item 记录结果到 `ZW_WD_RESULTS` JSON 文件（nodeid/status/message），
   由主脚本归并为 wpt.fyi 路径与子测形态。
"""
import json
import os
import traceback
from urllib.parse import urlunsplit

import pytest


_EXPECTED_FAIL_REASON_LIMIT = 600


def _short(value):
    text = str(value) if value is not None else ""
    return text[-_EXPECTED_FAIL_REASON_LIMIT:]


@pytest.fixture(scope="session")
def url(server_config):
    """Harness 版 `url` fixture：任何 protocol 都走本机 HTTP 端口。"""

    def url(path, protocol="https", domain="", subdomain="", query="", fragment=""):
        host = server_config["domains"][domain][subdomain]
        port = server_config["ports"]["http"][0]
        return urlunsplit(("http", "{0}:{1}".format(host, port), path, query, fragment))

    return url


def pytest_configure(config):
    # tests/conftest.py 经 pytest_plugins 加载 tests.support.fixtures；其 `url`
    # fixture 定义在该模块里，优先级高于本插件/根 conftest。collection 之前
    # （fixture 尚未注册）直接替换模块属性为本插件的 HTTP 版 `url`。
    try:
        import tests.support.fixtures as wpt_fixtures
    except Exception:
        return
    wpt_fixtures.url = url


_results = {}
_collect_errors = []


def _record(nodeid, status, message):
    rec = _results.setdefault(nodeid, {"nodeid": nodeid, "status": None, "message": ""})
    # 优先级：Fail > Skip > Pass（setup/teardown 失败覆盖 call 结果）。
    if rec["status"] == "Fail":
        return
    if status == "Fail" or rec["status"] is None or status == "Skip":
        rec["status"] = status
        rec["message"] = message


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_makereport(item, call):
    outcome = yield
    report = outcome.get_result()
    if report.when == "setup":
        if report.failed:
            _record(report.nodeid, "Fail", "setup: " + _short(report.longrepr))
        elif report.skipped:
            _record(report.nodeid, "Skip", _short(report.longrepr))
    elif report.when == "call":
        if report.passed:
            _record(report.nodeid, "Pass", "")
        elif report.failed:
            _record(report.nodeid, "Fail", _short(report.longrepr))
        elif report.skipped:
            _record(report.nodeid, "Skip", _short(report.longrepr))
    elif report.when == "teardown":
        if report.failed:
            _record(report.nodeid, "Fail", "teardown: " + _short(report.longrepr))


def pytest_collectreport(report):
    if report.failed:
        _collect_errors.append(
            {"nodeid": report.nodeid, "message": _short(getattr(report, "longrepr", ""))}
        )


def pytest_sessionfinish(session, exitstatus):
    out = os.environ.get("ZW_WD_RESULTS")
    if not out:
        return
    payload = {
        "exitstatus": int(exitstatus),
        "items": list(_results.values()),
        "collect_errors": _collect_errors,
    }
    try:
        with open(out, "w", encoding="utf-8") as handle:
            json.dump(payload, handle, ensure_ascii=False)
    except OSError:
        traceback.print_exc()
