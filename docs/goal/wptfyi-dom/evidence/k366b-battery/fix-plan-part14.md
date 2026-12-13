# k366b 返修草案（电池收尾后应用——marker 前禁编辑 part14/part04）

## 判读事实（dp 腿，双臂完跑）
- CE 页 20F→20P（A 族目标）＋zz-k366a-shadowkey 1F→1P＋zz-k366a3-shadowkey 20F→20P
  （兄弟刀 k366a 探针页在语料内，同根因连带翻绿——记账不主张增益，收尾后查 NOTICE
  决定是否 sweep）。
- **唯一 P2F 回归**：`domparsing/positional-methods.html :: setHTMLUnsafe on an html
  element succeeds`（base Pass→new Fail，错误 `Cannot read properties of null
  (reading 'querySelector')`）。
- 根因：part14 臂 `__zwSanSetHtml(null, null, this, …)` 误域——impl 契约
  （part13 `_zwSanSetHtmlImpl` 注释）**target 非 null＝ShadowRoot mock 域**
  （childNodes 数组 splice、无引擎写）；真元素接收者树 diverge。行为断言（CE 构造
  阻断）mock 域可过，终树断言（doc.body.querySelector）暴露。

## 修法定案：prototype 臂改串级净化＋innerHTML 写链
`_zwTtInstallElemSetHtmlUnsafe` value 函数体（part14:1597-1620 现 knife 形）整段换为：

```js
        value: function (html, options) {
          var sv;
          if (_zwTtEnforced()) {
            sv = String(_zwTtSinkValue('TrustedHTML', html, 'Element setHTMLUnsafe'));
            // 刀k366b：createHTML 后 default policy createParserOptions 链
            // （part04 trap 臂同形——返回值校验 TypeError，processed.sanitizer
            // 经 _zwSanResolveOptions 既有管道消费）。
            // https://wicg.github.io/sanitizer-api/#integrate-with-trusted-types
            if (typeof globalThis.__zwSanProcessParserOptions === 'function') {
              options = globalThis.__zwSanProcessParserOptions(options);
            }
          } else {
            sv = (html == null) ? '' : String(html);
          }
          // 刀k366b 返修：真元素接收者消毒走串级净化管道（part13 导出
          // `__zwSanSanitizeString`＝刀⑩ detached 物化＋共享 _zwSanFilterList 臂；
          // sanitizer 缺席 resolve null → 原串零变化＝pre-knife raw innerHTML
          // 基线逐字节保持）＋既有 innerHTML 写链。初版返修形
          // `__zwSanSetHtml(null, null, this, …)` 误域——impl 契约 target 非 null
          // ＝ShadowRoot mock 域（childNodes splice 无引擎写），真元素树 diverge
          // （positional-methods「setHTMLUnsafe on an html element succeeds」
          // doc.body null＝电池 dp 腿唯一 P2F）。CE 页 B 族增益面与 sel/handle 域
          // 同一过滤管道保持。
          // https://wicg.github.io/sanitizer-api/#dom-element-sethtmlunsafe
          if (typeof globalThis.__zwSanSanitizeString === 'function') {
            sv = globalThis.__zwSanSanitizeString(sv, options, false);
          }
          if (typeof globalThis.__zwTtBypassNextSink === 'function') globalThis.__zwTtBypassNextSink();
          this.innerHTML = sv;
        },
```

要点：
- 弃 `__zwSanSetHtml` 调用与 `__zwTtCspDirty()`（CspDirty 是 trap 臂包
  __zwSanSetHtml 写面的后置脏位；innerHTML 写链回 pre-knife 旗形＝tt 基线）。
- enforced 分支 processParserOptions 保留（TT enforced＋default policy 面行为
  与现 knife 形一致）。
- runScripts:true 不经本臂执行（innerHTML 链不跑 script）＝pre-knife 同形；
  FIXME 不扩（dp comm 无该面行，tt judge 待核）。

## 电池收尾后顺序
1. 五腿 judge（tt/san/wc/dom）——注意 tt/san/wc/dom 判读的是现 knife 字节
   （810fbb12），返修字节需对受影响腿重跑。
2. 应用本返修 → 拼接 node --check。
3. solo 四页：positional-methods（P2F 行→P）、CE 页（122P/0F 保持）、
   tt 风险页（unsafe-and-trusted-types 族 spot）、san 语料 setHTMLUnsafe 面 spot。
4. 语料 setHTMLUnsafe 暴露普查（wc/dom corpus grep）决定补腿范围；
   dp/tt/san 三腿返修字节重跑 judge（dp 3.4m＋tt 8m＋san 5.8m）。
5. 证据文档 §5 改写（判读＋返修谱系）、master.md 条目、工件入库、guard、
   提交（fixup 形独立 commit）、pull --rebase、push、lark 收账。
