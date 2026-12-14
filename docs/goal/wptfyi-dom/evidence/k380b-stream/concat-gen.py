#!/usr/bin/env python3
"""k380b 拼接体语法门生成器：按 js_dom_bridge.rs include_str! 实际序拼接全部
shim part → /tmp/k380b-concat.js，随后 node --check。"""
import re
import pathlib

# 仓库根按本文件位置上溯解析（evidence/k380b-stream 上溯 5 级），不硬编码本机路径
root = pathlib.Path(__file__).resolve().parents[5]
bridge = (root / "crates/engine/src/js_dom_bridge.rs").read_text(encoding="utf-8")
order = re.findall(r'include_str!\("js_dom_shim/([^"]+)"\)', bridge)
seen = []
for name in order:
    if name not in seen:
        seen.append(name)
parts = sorted((root / "crates/engine/src/js_dom_shim").glob("part*.js"))
ondisk = {p.name for p in parts}
missing = ondisk - set(seen)
out = []
for name in seen:
    out.append((root / "crates/engine/src/js_dom_shim" / name).read_text(encoding="utf-8"))
    out.append("\n;\n")
body = "".join(out)
pathlib.Path("/tmp/k380b-concat.js").write_text(body, encoding="utf-8")
print(f"parts_in_bridge_order={len(seen)} on_disk={len(ondisk)} missing_from_bridge={sorted(missing)}")
print(f"concat_bytes={len(body)}")
