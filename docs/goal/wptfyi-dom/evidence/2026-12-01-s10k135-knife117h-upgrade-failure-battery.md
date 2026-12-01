# 刀117h：升级失败原型面分歧与跨 realm 定向路由（s10k135 判读）

- 刀面：part01（R206 成员赋值导出印记）＋part03（升级失败原型/定向路由/栈式 existing）＋part05（R181 全清单幂等补转）＋part06（createElement 面回滚参数）＋part09（钉测）
- 提交：`8cbe8c0bc`（HEAD 228e22c46 基）
- 终形 bin：`/tmp/k117h6-arm.bin` md5 `5de5ec3a4cb669e1aabb307d9e80c9b3`
- 废弃 bin：v1 `28eed330`（无条件回滚）→v2 `15ec6709`（is/tag 反查）→v3 `daa5658f`（参数化）→v4 `26dd0a16`（tag 表终形）→v5 `14430c01`（栈式 existing 前）；基线臂 `/tmp/k117g2-arm.bin` md5 `0745da1b`

## 一、根因链（probe 两轮定谳）

靶页 `upgrade-custom-element-error-event` 2F（Test1/2 autonomous 三窗形）：

1. **R181 转发表盲区**：iframe realm 接口转发只走 `__zwHtmlTagIface` 值集（有专属
   tag 的接口），HTMLUnknownElement 是 fallback 接口无专属 tag 不在表 → 第二窗
   `w2.HTMLUnknownElement` undefined → `elem instanceof w2.HTMLUnknownElement`
   抛 TypeError → 页面翻面。part05 转发循环后按 `_zwHtmlElementIfaces` 全清单幂
   等补转（`win[name]===undefined && globalThis[name]` 才写，不遮蔽 per-realm 安装）。
2. **R206 导出印记盲区**：刀70 realm 导出印记只扫裸名赋值（`MyElement = class`），
   `self.MyElement = class` 前缀形态不匹配 → ctor 无 `_zwRealmWin` 印记 → s358
   上报 `_k117hCtorRealmWin` 反查 null → error 事件 target 走主窗路径非 definition
   realm。part01 扫描循环加成员赋值臂（`/^(?:self|window)\.(\w+)\s*=/` 提取名），
   导出后缀对 `self.` 形态只补印记＋`__zwRealmOf` 注册不重复写属性。
3. **升级抛错原型残留**：升级路径 constructor throw 后未回滚原型，custom prototype
   残留 → `instanceof HTMLUnknownElement` false（autonomous 面）。

## 二、四页期望分歧定谳与终形（v4 tag 表判定）

| 页 | 形态 | tag 在 `__zwHtmlTagIface` | 期望 | 终形 |
|----|----|----|----|----|
| upgrade-custom-element-error-event | createElement | 否（autonomous） | 回滚 unknown | ✅ |
| parser-fallsback-to-unknown-element | parse | 否 | 回滚 unknown | ✅ |
| customized-built-in-constructor-exceptions | parse `<video is>` | 是（customized） | 保留 MyCustomVideo | ✅ |
| Document-createElement-customized-builtins | createElement | 是 | throw 无原型钉 | ✅ |

统一规则＝**autonomous 全面回滚／customized 统一保留**，按 tag 表判定而非按升级
面（v1 无条件回滚被 cbie 页 4F 假回归证伪；v3 仅 createElement 面回滚被
parser-fallsback parse 形证伪）。v6 附两修正：

- **ctor return 非 Element**：derived ctor 显式 `return object` 覆写 this——spec
  视同 throw 进失败臂（parser-fallsback return Text/non-Element 双钉），TypeError
  上报＋回滚同 throw 臂。
- **`_zwCeExisting` 栈式保存恢复**（v5→v6）：v5 return 检查误伤 Construct 页——
  ctor 体 super() 前嵌套 createElement（scopedRegistry2 形）内层 `_ceRunCtor`
  覆盖 existing 标量 → 外层 super() 落空走 WC-M1 new.target 新造臂 → 返回 this≠el
  被误判 return-override。栈式 `prevExisting` 保存恢复后 REG 4F→0；剩余 1F
  「ABElement scoped-registry-only 构造应抛未抛」**基线臂（k117g2 bin）同页同子测
  同红＝既有**，scoped registry 构造校验域非本刀域。

## 三、电池九腿判读（vs k117g2 腿锚＝HEAD 态，逐腿对账）

| 腿 | 判读 |
|----|----|
| solo | 字节级恒等（F=7） |
| domparsing | 字节级恒等（117F） |
| dom | F=8 集恒等（comm=0）；P 60223→60202 −21＝Range-mutations 巨页截断落位已知噪声 |
| quirks | 字节级恒等（35F） |
| wc | **FIXED=16 / REG=0**（787→771） |
| domxpath | 字节级恒等（0F） |
| tt | F=15 集恒等（comm=0；行 diff 仅 CSP diag 计数器文本 `~ 6` vs `~ 5`） |
| san | 字节级恒等（5F） |
| reftest | Layout 521/521＋Text 204/204 |

**wc FIXED=16 构成**（六页全落刀面）：upgrading-parser-created-element ×4＋
parser-fallsback-to-unknown ×4＋Document-createElement ×3＋
upgrade-custom-element-error-event ×2（靶页 2F→2P）＋
parser-uses-constructed-element ×2＋cross-realm-callback-report-exception ×1。
REG=0（v5 的 Construct REG=1 由 v6 栈修复消除）。

判读便利：HEAD 自 k117g 后仅动 docs，k117g2 九腿日志即逐腿完美锚——五腿
cmp 字节恒等直接闭合，dom/tt 用 F 集 comm＝0 闭合。

## 四、钉测与全套验证

- `test_custom_element_upgrade_failure_k117h`（part09 +76）：autonomous parse 形
  回滚＋customized parse 形保留＋autonomous createElement 对称回滚＋ctor return
  Text 失败臂＋error 事件上报。**九段全绿**：4×`err:true`＝每次升级失败**同步**
  派发 error 事件且 `event.error instanceof Error`（spec #upgrade-a-custom-element
  catch 段同步 report 的直接证据）；5 行为面回滚/保留语义。首版期望串只写单次
  err 段红——同步逐相派发比预期更强，改期望串后绿（无行为改动）。
- 引擎套 --lib **4485P/4F**（4484＋本钉测；4 红＝r138/t54/r41/r2979 HEAD 既有）。
- fmt 零 diff；clippy `-p zero-engine` 零告警；pre-commit-guard PASS（5 文件
  +202/−8，零发现零提醒）。

## 五、挂账

- upg 页 Test3/4 customized built-in 支持域：`assert_implements
  supportsCustomizedBuiltinElements` 基线 pending:2 卡死（支持域探测既有，独立刀候选）。
- Construct 页 1F（ABElement scoped-registry-only 构造应抛未抛）：基线同红既有，
  scoped registry 构造校验域。
- popovertarget.html 3F（referenceTarget×popover 激活交叉）／cbie 页 2F（既有域外红）：
  刀117g 挂账延续。
- k111 +1198P 腿口径 census 并账延续。
