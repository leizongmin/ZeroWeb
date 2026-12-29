//! QuickJS 引擎运行时实现。
//!
//! 封装 rquickjs，提供轻量级 JavaScript 脚本执行沙箱。
//! QuickJS 是一个小巧且可嵌入的 JS 引擎，支持 ES2023 规范的大部分特性。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::{HostCallTraceGuard, SandboxConfig, ScriptError, ScriptResult};

/// 宿主回调类型（与 V8Sandbox 的 HostCallback 一致）。
type HostCallback = Arc<dyn Fn(&[String]) -> String + Send + Sync>;

/// 执行超时装载守卫：`arm` 设 `timeout_deadline = now + timeout_ms`（timeout_ms > 0），
/// Drop 时清 deadline，防 interrupt handler 误伤后续 execute。
///
/// R3400：QuickJS interrupt handler 在 runtime 级注册（跨 execute 持续），故每次
/// execute 须显式 arm/disarm 截止时刻——guard Drop 保证即便 eval 出错提前返回也清。
struct TimeoutGuard {
    deadline: Arc<Mutex<Option<Instant>>>,
}

impl TimeoutGuard {
    /// 装载超时：timeout_ms > 0 时设 deadline = now + timeout_ms，返回 guard。
    fn arm(deadline: &Arc<Mutex<Option<Instant>>>, timeout_ms: u64) -> Self {
        if timeout_ms > 0
            && let Ok(mut g) = deadline.lock()
        {
            *g = Some(Instant::now() + std::time::Duration::from_millis(timeout_ms));
        }
        TimeoutGuard {
            deadline: Arc::clone(deadline),
        }
    }
}

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = self.deadline.lock() {
            *g = None;
        }
    }
}

/// QuickJS 脚本沙箱 — 封装一个 QuickJS Runtime 和 Context。
///
/// # 与 V8Sandbox 的差异
///
/// - QuickJS 是解释器，V8 是 JIT 编译器，性能差异显著
/// - QuickJS 体积小（约 700KB），适合嵌入式场景
/// - 两者提供相同的 [`execute()`]/[`execute_json()`]/[`register_callback()`] 接口
/// - 两者都经 `timeout_ms` 强制执行超时：V8 用 SEC-13 看门狗 `terminate_execution`，
///   QuickJS 用 `set_interrupt_handler`（R3400 对齐——旧实现 `set_timeout_ms` 是静默
///   no-op，`while(true){}` 永久挂死，无执行中断）。
///
/// # 线程安全
///
/// QuickJS Runtime 不是线程安全的。每个线程应创建独立的沙箱实例。
///
/// # 回调注册
///
/// `register_callback` 存储回调列表，每次 `execute` 新建 Context 时重挂到全局对象
/// （QuickJS 每次 execute 独立 Context，与 V8 持久化 Context 语义不同）。
pub struct QuickJSSandbox {
    runtime: rquickjs::Runtime,
    config: SandboxConfig,
    callbacks: Vec<(String, HostCallback)>,
    /// 持久上下文（`persistent_context: true` 时跨 execute 复用，2026-08-08——
    /// 对齐 V8 持久化语义；false 时每次 execute 新建 = 旧行为状态隔离）。
    context: Option<rquickjs::Context>,
    /// R3400：执行超时截止时刻。`Some(d)` 时，interrupt handler 在 `now >= d` 返 true
    /// 中断执行。execute 前 set（= now + timeout_ms），后 clear。与 runtime 级
    /// `interrupt_handler` 共享（handler 构造时 clone 一份）。
    timeout_deadline: Arc<Mutex<Option<Instant>>>,
    /// R3400：标记本次 execute 是否因超时被 interrupt handler 中断（execute 后据此
    /// 把 QuickJS 抛出的 uncatchable 异常映射为 `ScriptError::Timeout`，区别于普通
    /// RuntimeError）。每次 execute 前 reset。
    timeout_fired: Arc<AtomicBool>,
    /// performance-api-compat M2-S1：long task 观察器（None = 未订阅零开销）。
    long_task_observer: Option<crate::LongTaskObserver>,
}

impl QuickJSSandbox {
    /// 创建新的 QuickJS 脚本沙箱。
    ///
    /// 使用默认配置。
    pub fn new() -> Result<Self, ScriptError> {
        Self::with_config(SandboxConfig::default())
    }

    /// 使用指定配置创建 QuickJS 脚本沙箱。
    pub fn with_config(config: SandboxConfig) -> Result<Self, ScriptError> {
        let runtime = rquickjs::Runtime::new()
            .map_err(|e| ScriptError::EngineUnavailable(format!("failed to create QuickJS runtime: {e}")))?;

        // 配置内存限制
        if config.heap_limit > 0 {
            runtime.set_memory_limit(config.heap_limit);
        }

        // R3400：注册执行超时 interrupt handler（镜像 V8 SEC-13 看门狗）。
        // QuickJS 解释器周期性调此 handler：若当前有 deadline 且 now >= deadline，
        // 返 true 抛 uncatchable 异常中断执行（`while(true){}` 等）。timeout_ms=0 时
        // deadline 恒为 None，handler 永不中断（无超时语义不变）。
        let timeout_deadline: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let timeout_fired = Arc::new(AtomicBool::new(false));
        {
            let dl = Arc::clone(&timeout_deadline);
            let fired = Arc::clone(&timeout_fired);
            runtime.set_interrupt_handler(Some(Box::new(move || {
                let exceed = dl
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .is_some_and(|deadline| Instant::now() >= deadline);
                if exceed {
                    fired.store(true, Ordering::Release);
                    true // 中断执行
                } else {
                    false
                }
            })));
        }

        Ok(Self {
            runtime,
            config,
            callbacks: Vec::new(),
            context: None,
            timeout_deadline,
            timeout_fired,
            long_task_observer: None,
        })
    }

    /// 执行 JavaScript 代码并返回字符串结果。
    ///
    /// `persistent_context: true` 时复用持久 Context（跨 execute 保留全局状态——
    /// 对齐 V8；shim 注入 + 后续脚本引用的模式依赖此语义）；false 时每次新建
    /// Context（状态隔离，旧行为）。
    pub fn execute(&mut self, code: &str) -> Result<ScriptResult, ScriptError> {
        self.execute_with_catch(code, None)
    }

    /// s369：classic 直编译 + in-execute catch 面（V8 腿 [`crate::v8_runtime`] 同名
    /// 方法同契约——异常原值挂 `globalThis.__zw_e` → 运行 catch_js（错误吞没）→
    /// job queue 排空 → 删 `__zw_e` → Err（消息提取同既有面）。序 = wrapper 车道
    /// s335 精确同构 `[error 同步派发, 体内微任务, load 微任务]`。
    pub fn execute_classic(&mut self, code: &str, catch_js: &str) -> Result<ScriptResult, ScriptError> {
        self.execute_with_catch(code, Some(catch_js))
    }

    fn execute_with_catch(&mut self, code: &str, catch_js: Option<&str>) -> Result<ScriptResult, ScriptError> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return Err(ScriptError::InvalidInput("script is empty".into()));
        }

        let start = std::time::Instant::now();

        // R78：脚本源码直接经 JS_Eval(GLOBAL) 执行（见 eval_in_ctx）——不再包
        // `String(eval("..."))`（JS 层直接 eval，QuickJS 下全局声明丢失，两引擎分歧）。
        // 结果 String() coerce 由 eval_in_ctx 的 JS_ToString 承担（execute 契约不变）。
        let wrapped = trimmed.to_string();

        let result = self.run_eval(&wrapped, self.config.timeout_ms, catch_js);

        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        self.notify_long_task(elapsed_ms);
        match result {
            Ok(value) => Ok(ScriptResult {
                value,
                execution_time_ms: elapsed_ms,
            }),
            Err(e) => Err(e),
        }
    }

    /// 在（持久或新建的）Context 中执行包装脚本（带 timeout 装载 + 超时映射）。
    ///
    /// R3400：`timeout_ms > 0` 时 arm 截止时刻 = now + timeout_ms；interrupt handler 到期
    /// 返 true 抛 uncatchable 异常 → eval 返 `Error::Exception`。`run_eval` 据超时标志把
    /// 该异常映射为 `ScriptError::Timeout`（区别普通 RuntimeError），与 V8 SEC-13 对齐。
    /// `timeout_ms = 0` 时不 arm（无超时，旧行为不变）。
    fn run_eval(&mut self, wrapped: &str, timeout_ms: u64, catch_js: Option<&str>) -> Result<String, ScriptError> {
        // 重置超时标志（上一轮 execute 若超时已置位）。
        self.timeout_fired.store(false, Ordering::Release);
        // arm 超时（guard Drop 时清 deadline，防 interrupt handler 误伤后续 execute）。
        let _guard = TimeoutGuard::arm(&self.timeout_deadline, timeout_ms);

        let result = self.eval_wrapped(wrapped, catch_js);

        // 超时优先于 RuntimeError 报告（与 V8 execute 一致：terminate_execution 后
        // TryCatch 表现为异常，须先于 RuntimeError 判 Timeout）。
        if self.timeout_fired.load(Ordering::Acquire) {
            return Err(ScriptError::Timeout(format!("{}ms", self.config.timeout_ms)));
        }
        result
    }

    /// 在（持久或新建的）Context 中执行包装脚本并提取 JS 异常消息。
    fn eval_wrapped(&mut self, wrapped: &str, catch_js: Option<&str>) -> Result<String, ScriptError> {
        let result: Result<String, ScriptError> = (|| {
            if self.config.persistent_context {
                // 持久上下文：首次创建后复用（V8 persistent_context 对齐，
                // 2026-08-08：修复 QuickJS 下 shim 注入状态跨 execute 丢失）
                if self.context.is_none() {
                    self.context = Some(
                        rquickjs::Context::full(&self.runtime)
                            .map_err(|e| ScriptError::EngineUnavailable(format!("failed to create context: {e}")))?,
                    );
                }
                let persistent = self.context.as_ref().expect("context created above");
                persistent.with(|ctx| Self::eval_in_ctx(self, ctx, wrapped, catch_js))
            } else {
                let ctx = rquickjs::Context::full(&self.runtime)
                    .map_err(|e| ScriptError::EngineUnavailable(format!("failed to create context: {e}")))?;
                ctx.with(|ctx| Self::eval_in_ctx(self, ctx, wrapped, catch_js))
            }
        })();
        result
    }

    /// 在给定 Ctx 中执行脚本 + 回调安装 + 错误消息提取。
    ///
    /// R78：改用 C API `JS_Eval` + `JS_EVAL_TYPE_GLOBAL`（全局代码语义）——旧包装
    /// `String(eval("..."))` 是 JS 层**直接 eval**，QuickJS 下 `function`/`var` 声明
    /// 落在 eval 临时词法环境而非全局对象，跨 `execute`（即跨页面 `<script>`）全部
    /// 丢失（quickjs WPT dom/traversal `assert_node is not defined` 47F 整簇根因）；
    /// V8 经 `Script::compile+run` 是全局代码语义，声明落全局——两引擎行为分歧。
    /// `JS_EVAL_TYPE_GLOBAL` 是 QuickJS 中唯一让 `fd->is_global_var` 恒真的形态
    /// （quickjs.c js_parse_program：GLOBAL/MODULE 或非 strict——JS 间接 eval `(0,eval)`
    /// 对 'use strict' 脚本体仍落临时环境，实测 probe 否决），与 V8 Script::run 等价。
    /// 不加 `JS_EVAL_FLAG_STRICT`：页面 classic 脚本默认非严格（脚本体自带 'use strict'
    /// 指令时由 parser 自行进入严格模式，声明仍全局可见）。
    /// https://tc39.es/ecma262/#sec-globaldeclarationinstantiation
    fn eval_in_ctx(
        sandbox: &QuickJSSandbox,
        ctx: rquickjs::Ctx,
        code: &str,
        catch_js: Option<&str>,
    ) -> Result<String, ScriptError> {
        sandbox.install_callbacks(&ctx);
        use rquickjs::qjs as qjs_sys;

        // 全局代码执行（无强制 strict）。CString 内嵌 NUL 会截断脚本——与旧包装同限制
        //（旧 String(eval("…")) 的 Rust {:?} 转义同样无法携带 NUL），如实报错。
        let c_code =
            std::ffi::CString::new(code).map_err(|_| ScriptError::InvalidInput("script contains NUL byte".into()))?;
        let file_name = b"execute\0";
        // SAFETY: ctx 由持久 Context 的 with 借出，原生指针经 as_raw 同源取得；
        // input/file_name 为有效 C 字符串，len 与 input 一致。返回 JSValue 归本调用
        // 所有，异常路径/使用后经 JS_FreeValue 释放。
        let raw = unsafe {
            qjs_sys::JS_Eval(
                ctx.as_raw().as_ptr(),
                c_code.as_ptr(),
                code.len() as u64,
                file_name.as_ptr().cast(),
                qjs_sys::JS_EVAL_TYPE_GLOBAL as ::std::os::raw::c_int,
            )
        };
        if unsafe { qjs_sys::JS_IsException(raw) } {
            // 提取 JS 异常具体消息：rquickjs Error::Exception 的 Display 只有
            // "Exception generated by QuickJS"（不含 message）——用 ctx.catch() 取
            // 真实 error.message（2026-08-08 修复，保持原错误提取语义）。
            let caught = ctx.catch();
            let (error_name, base_msg) = if let Some(object) = caught.as_object() {
                (
                    object
                        .get::<_, Option<String>>("name")
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                    object
                        .get::<_, Option<String>>("message")
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                )
            } else {
                (String::new(), String::new())
            };
            let msg = if error_name.is_empty() && base_msg.is_empty() {
                "Exception generated by QuickJS".to_string()
            } else {
                format!("Exception generated by QuickJS: {error_name}: {base_msg}")
            };
            // s369 in-execute catch 面：异常原值挂 `__zw_e` → raw 评 catch 片（错误
            // 吞没）→ job queue 排空（体内微任务先于 load 微任务，FIFO 同 V8 检查点）
            // → 删 `__zw_e`。与 V8 `run_catch_face` 逐点同构。
            if let Some(catch_src) = catch_js {
                let globals = ctx.globals();
                let _ = globals.set("__zw_e", caught.clone());
                Self::eval_global_raw(&ctx, catch_src);
                let mut jobs = 0;
                while jobs < 10_000 && ctx.execute_pending_job() {
                    jobs += 1;
                }
                Self::eval_global_raw(&ctx, "try{delete globalThis.__zw_e}catch(e){}");
            }
            return Err(if error_name == "SyntaxError" {
                ScriptError::CompileError(msg)
            } else {
                ScriptError::RuntimeError(msg)
            });
        }

        // QuickJS microtask/job queue：Promise .then 等回调在 job queue，须手动 drain
        //（V8 eval 后自动执行；QuickJS 不自动——2026-08-08 修复 async 测试）。
        // 上限防无限 job 链（恶意/失控脚本）；正常 Promise 链远低于此。
        let mut jobs = 0;
        while jobs < 10_000 && ctx.execute_pending_job() {
            jobs += 1;
        }

        // 结果 String() coerce（execute 契约：任意完成值的字符串表示）。
        // SAFETY: raw 是本调用所有的非异常 JSValue；JS_ToString 可能分配新值，
        // 两者均经 JS_FreeValue 释放；JS_ToCStringLen2 返回的 C 字符串经 JS_FreeCString 释放。
        // SAFETY: cstr 非 null 分支才解引用；from_raw_parts 的长度来自同一次
        // JS_ToCStringLen2 写回的 plen，与 C 字符串实际长度一致。
        unsafe {
            let sval = qjs_sys::JS_ToString(ctx.as_raw().as_ptr(), raw);
            let mut len = 0u64;
            let cstr = qjs_sys::JS_ToCStringLen2(ctx.as_raw().as_ptr(), &mut len, sval, false);
            let out = if cstr.is_null() {
                Err(ScriptError::RuntimeError("failed to convert result".into()))
            } else {
                let bytes = std::slice::from_raw_parts(cstr.cast::<u8>(), len as usize);
                Ok(String::from_utf8_lossy(bytes).into_owned())
            };
            if !cstr.is_null() {
                qjs_sys::JS_FreeCString(ctx.as_raw().as_ptr(), cstr);
            }
            qjs_sys::JS_FreeValue(ctx.as_raw().as_ptr(), sval);
            qjs_sys::JS_FreeValue(ctx.as_raw().as_ptr(), raw);
            out
        }
    }

    /// s369：catch 片专用 raw 评（GLOBAL 语义——片体与体同全局环境；无回调装载、
    /// 无 job 排空、无结果提取；异常吞没返 false）。rquickjs 无直删 API，`__zw_e`
    /// 清除面也走本入口（`delete globalThis.__zw_e` 片）。
    fn eval_global_raw(ctx: &rquickjs::Ctx, code: &str) -> bool {
        use rquickjs::qjs as qjs_sys;
        let Ok(c_code) = std::ffi::CString::new(code) else {
            return false;
        };
        // SAFETY: ctx 由持久 Context 的 with 借出，原生指针经 as_raw 同源取得；
        // input/file_name 为有效 C 字符串。返回 JSValue 归本调用所有，立即释放。
        unsafe {
            let raw = qjs_sys::JS_Eval(
                ctx.as_raw().as_ptr(),
                c_code.as_ptr(),
                code.len() as u64,
                c"execute_classic_catch".as_ptr(),
                qjs_sys::JS_EVAL_TYPE_GLOBAL as ::std::os::raw::c_int,
            );
            let is_exc = qjs_sys::JS_IsException(raw);
            qjs_sys::JS_FreeValue(ctx.as_raw().as_ptr(), raw);
            !is_exc
        }
    }

    /// 执行 JavaScript 代码并返回 JSON 字符串结果。
    ///
    /// 使用 `JSON.stringify()` 将结果序列化为 JSON 字符串。
    /// 如果结果无法序列化，返回 `undefined`。
    pub fn execute_json(&mut self, code: &str) -> Result<ScriptResult, ScriptError> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return Err(ScriptError::InvalidInput("script is empty".into()));
        }

        let start = std::time::Instant::now();

        // 使用 JSON.stringify 包装脚本 — 直接在顶层计算
        let wrapped = format!(
            "(function() {{ try {{ var __r = eval({quoted:?}); return JSON.stringify(__r); }} catch(e) {{ return String(e); }} }})()",
            quoted = trimmed
        );

        // R3400：经 run_eval 装载超时 + 映射 Timeout（与 execute 同路径）。
        let result = self.run_eval_json(&wrapped, self.config.timeout_ms);

        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        self.notify_long_task(elapsed_ms);
        match result {
            Ok(value) => Ok(ScriptResult {
                value,
                execution_time_ms: elapsed_ms,
            }),
            Err(e) => Err(e),
        }
    }

    /// `execute_json` 的超时装载 + JSON-wrap eval（镜像 [`Self::run_eval`]）。
    fn run_eval_json(&mut self, wrapped: &str, timeout_ms: u64) -> Result<String, ScriptError> {
        self.timeout_fired.store(false, Ordering::Release);
        let _guard = TimeoutGuard::arm(&self.timeout_deadline, timeout_ms);

        let result: Result<String, ScriptError> = (|| {
            let ctx = rquickjs::Context::full(&self.runtime)
                .map_err(|e| ScriptError::EngineUnavailable(format!("failed to create context: {e}")))?;

            ctx.with(|ctx| {
                self.install_callbacks(&ctx);
                let result: rquickjs::String = ctx.eval(wrapped).map_err(|e| {
                    // 提取 JS 异常具体消息：rquickjs Error::Exception 的 Display 只有
                    // "Exception generated by QuickJS"（不含 message），无法定位问题——
                    // 用 ctx.catch() 取真实 error.message（2026-08-08 修复）。
                    let msg = match &e {
                        rquickjs::Error::Exception => {
                            let caught = ctx.catch();
                            let exc_msg = if caught.is_object() {
                                caught
                                    .as_object()
                                    .and_then(|o| o.get::<_, Option<String>>("message").ok().flatten())
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            };
                            if exc_msg.is_empty() {
                                format!("{e}")
                            } else {
                                format!("{e}: {exc_msg}")
                            }
                        }
                        _ => format!("{e}"),
                    };
                    if msg.contains("SyntaxError") || msg.contains("syntax error") {
                        ScriptError::CompileError(msg)
                    } else {
                        ScriptError::RuntimeError(msg)
                    }
                })?;

                let value: String = result
                    .get()
                    .map_err(|e| ScriptError::RuntimeError(format!("failed to convert result: {e}")))?;

                Ok(value)
            })
        })();

        if self.timeout_fired.load(Ordering::Acquire) {
            return Err(ScriptError::Timeout(format!("{}ms", self.config.timeout_ms)));
        }
        result
    }

    /// 返回 QuickJS 引擎版本号。
    pub fn quickjs_version() -> &'static str {
        "QuickJS (via rquickjs 0.7)"
    }

    /// 返回沙箱配置的引用。
    pub fn config(&self) -> &SandboxConfig {
        &self.config
    }

    /// 注册宿主回调，挂为全局函数 `name`（与 V8Sandbox::register_callback 语义一致）。
    ///
    /// 回调存入列表，每次 `execute` 新建 Context 时重挂到全局对象。
    #[allow(clippy::type_complexity)]
    pub fn register_callback(&mut self, name: &str, callback: Box<dyn Fn(&[String]) -> String + Send + Sync>) {
        let cb: HostCallback = Arc::from(callback);
        // 同名重注册 = 替换（最后注册者胜）——与 V8Sandbox 同型修复：宿主每次脚本
        // 执行都会全量重注册回调面，不去重时 `callbacks` 随脚本数无界增长、
        // `install_callbacks` 每次按注册史全量重装 O(n)、整页脚本累计 O(n²)。
        match self.callbacks.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = cb,
            None => self.callbacks.push((name.to_string(), cb)),
        }
    }

    /// 设置脚本执行超时（毫秒），0 表示无超时。
    pub fn set_timeout_ms(&mut self, timeout_ms: u64) {
        self.config.timeout_ms = timeout_ms;
    }

    /// performance-api-compat M2-S1：注册/撤销 long task 观察器（trait 委托实现）。
    pub fn set_long_task_observer(&mut self, observer: Option<crate::LongTaskObserver>) {
        self.long_task_observer = observer;
    }

    /// execute 返回前的 long task 通知（≥ [`crate::LONG_TASK_THRESHOLD_MS`]，
    /// 镜像 [`crate::V8Sandbox`] 同名逻辑；execute 尾部统一触发）。
    fn notify_long_task(&self, execution_time_ms: f64) {
        if execution_time_ms >= crate::LONG_TASK_THRESHOLD_MS
            && let Some(observer) = &self.long_task_observer
        {
            observer(execution_time_ms);
        }
    }

    /// 重置持久上下文，保留宿主回调以便在下一个 document 中重新安装。
    pub fn reset_context(&mut self) {
        self.context = None;
    }

    /// 将已注册的回调重挂到当前 Context 的全局对象（每次 execute 前调用）。
    fn install_callbacks(&self, ctx: &rquickjs::Ctx) {
        let globals = ctx.globals();
        for (name, cb) in &self.callbacks {
            let cb = Arc::clone(cb);
            let trace_name = name.clone();
            // 参数用 Coerced<String>（JS ToString 语义）——旧 Rest<String> 对数字参数
            // 报 "Error converting from js 'int' into type 'string'"（shim 调 __zw_setTimeout
            // 传 `delay|0` 数字），2026-08-08 修复（V8 侧自动 String 化无此问题）。
            let func = rquickjs::Function::new(
                ctx.clone(),
                move |args: rquickjs::function::Rest<rquickjs::Coerced<String>>| -> String {
                    let strs: Vec<String> = args.0.into_iter().map(|value| value.0).collect();
                    // P105 诊断：慢宿主调用归因（见 HOST_CALL_TRACE 注释）。
                    let _trace = HostCallTraceGuard::arm(&trace_name, &strs);
                    cb(&strs)
                },
            );
            if let Ok(f) = func {
                let _ = globals.set(name.as_str(), f);
            }
        }
        // 刀③③b：Function 构造器 TT 编译门跳板工厂（每次 execute 前与回调同批重挂）。
        self.install_tt_compile_trampoline(ctx);
    }

    /// 刀③③b（wptfyi-dom DC-2 切片 5）：Function 构造器 TT 编译门跳板工厂。
    ///
    /// 注册宿主全局 `__zwTtMakeCompileTrampoline(idx)`：返回可构造宿主函数，调用/
    /// 构造时按 idx 从 JS 侧注册表 `__zwTtTrampReg` 取 `{orig, gate, sink}`，以
    /// `(orig, args 数组, sink)` 调 gate 决定透传或门控。设计约束：
    /// - **宿主函数不推 JS 帧**——③③a 回退教训：JS 包装函数体会使 `new Function`
    ///   产物的编译归因位移到 shim 帧（p7 `helper-main.js:0` 型回归）；
    /// - `with_constructor(true)` 置可构造位（rquickjs `Function::new` 产物默认不可
    ///   构造，而页面以 `new Function(...)` 形态调用）；
    /// - gate 抛出的 EvalError 等异常经闭包 `Err` 返回值原样回抛（rquickjs 宿主
    ///   函数 Err 自动转抛，`Error::Exception` 分支即已挂起异常，不重复包裹）；
    /// - orig/gate/sink 存 JS 侧注册表而非宿主闭包捕获——rquickjs 0.7 无持久句柄，
    ///   JS 值随 ctx 生命周期，注册表放 JS 堆最简。
    ///
    /// V8 后端无本全局：part14 以 typeof 守卫整刀跳过（划界，与回调注册面解耦）。
    fn install_tt_compile_trampoline(&self, ctx: &rquickjs::Ctx) {
        if let Ok(factory) = rquickjs::Function::new(ctx.clone(), Self::make_tt_trampoline) {
            let _ = ctx.globals().set("__zwTtMakeCompileTrampoline", factory);
        }
    }

    fn make_tt_trampoline<'js>(
        ctx: rquickjs::Ctx<'js>,
        idx: rquickjs::Coerced<String>,
    ) -> rquickjs::Result<rquickjs::Function<'js>> {
        let idx = idx.0;
        let trampoline = rquickjs::Function::new(
            ctx,
            move |ctx: rquickjs::Ctx<'js>, args: rquickjs::function::Rest<rquickjs::Value<'js>>| {
                Self::tt_trampoline_call(&ctx, &idx, &args)
            },
        )?;
        Ok(trampoline.with_constructor(true))
    }

    /// 跳板单次调用体：注册表取 `{orig, gate, sink}`，参数装 JS 数组后交 gate 分派。
    fn tt_trampoline_call<'js>(
        ctx: &rquickjs::Ctx<'js>,
        idx: &str,
        args: &rquickjs::function::Rest<rquickjs::Value<'js>>,
    ) -> rquickjs::Result<rquickjs::Value<'js>> {
        let reg: rquickjs::Object = ctx.globals().get("__zwTtTrampReg")?;
        let entry: rquickjs::Object = reg.get(idx)?;
        let orig: rquickjs::Value = entry.get("orig")?;
        let gate_v: rquickjs::Value = entry.get("gate")?;
        let sink: rquickjs::Value = entry.get("sink")?;
        // rquickjs 0.7 无 Error::Message：非可调用时挂自定义消息异常，经 ctx.throw
        // 置为已挂起异常后以 Exception 标记回抛。
        let gate = match rquickjs::Function::from_value(gate_v) {
            Ok(f) => f,
            Err(_) => {
                let ex = rquickjs::Exception::from_message(ctx.clone(), "__zwTtTrampReg gate not callable")?;
                return Err(ctx.throw(ex.into_value()));
            }
        };
        let arr = rquickjs::Array::new(ctx.clone())?;
        for (i, v) in args.iter().enumerate() {
            arr.set(i, v.clone())?;
        }
        gate.call((orig, arr.into_value(), sink))
    }

    /// t-p103 D2-1 批决议的上下文内实现：逐条 call `__zwResolveCallback` + 每条后
    /// drain pending jobs（与 [`Self::eval_in_ctx`] 尾部同一 drain 循环与上限）。
    /// shim 未注入即整体 no-op（逐次 execute 的外层 if 守卫等价）；单条 call 失败
    ///（含超时中断异常）不阻断同批其余条目（逐条隔离）。
    fn resolve_batch_in_ctx(
        ctx: &rquickjs::Ctx,
        items: &[(String, String)],
        timeout_ms: u64,
        timeout_deadline: &Arc<Mutex<Option<Instant>>>,
    ) {
        // P103 返修 DEF-2：首次属性查找也须在超时保护内——页面可把 shim 全局重定义
        // 为自旋 getter，无保护的 globals().get 会触发 getter 执行任意 JS 且不受
        // 中断约束（与逐次 execute 的 run_eval arm 语义对齐）。
        let _lookup_guard = TimeoutGuard::arm(timeout_deadline, timeout_ms);
        let cb: rquickjs::Function = match ctx.globals().get("__zwResolveCallback") {
            Ok(f) => f,
            // 查找被中断/抛错（DEF-2 getter 场景）：取走异常不留滞留态。
            Err(_) => {
                let _ = ctx.catch();
                return;
            }
        };
        drop(_lookup_guard);
        for (id, result) in items {
            // 每跳独立超时装载（与逐次 execute 的 run_eval arm 语义一致）。
            let _guard = TimeoutGuard::arm(timeout_deadline, timeout_ms);
            let called: Result<rquickjs::Value, _> = cb.call((id.as_str(), result.as_str()));
            if called.is_err() {
                // P103 返修 DEF-3：取走滞留异常（含超时中断异常），与字符串路径
                // 的 ctx.catch() 消费对称；异常不跨条目/跨批滞留 rt。
                let _ = ctx.catch();
            }
            // 本跳的微任务整链排空后才处理下一跳（spec checkpoint 语义）。
            let mut jobs = 0;
            while jobs < 10_000 && ctx.execute_pending_job() {
                jobs += 1;
            }
        }
    }
}

/// 将 Rust 字符串转为 JS 字符串字面量（含两端双引号），转义特殊字符防注入。
/// 供 [`QuickJSSandbox::resolve_async_callback`] 把 `id`/`result` 安全嵌入执行脚本。
fn js_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl crate::Sandbox for QuickJSSandbox {
    fn execute(&mut self, code: &str) -> Result<ScriptResult, ScriptError> {
        QuickJSSandbox::execute(self, code)
    }
    fn js_heap_usage(&mut self) -> Option<crate::JsHeapUsage> {
        // JS_ComputeMemoryUsage 全运行时遍历——仅诊断仪拍调用（≥5s 窗一次），非热路径。
        let usage = self.runtime.memory_usage();
        Some(crate::JsHeapUsage {
            memory_used_size: usage.memory_used_size.max(0) as u64,
            malloc_size: usage.malloc_size.max(0) as u64,
        })
    }
    fn execute_classic(&mut self, code: &str, catch_js: &str) -> Result<ScriptResult, ScriptError> {
        QuickJSSandbox::execute_classic(self, code, catch_js)
    }
    fn resolve_async_callback(&mut self, id: &str, result: &str) {
        // 2026-08-08 修复：旧实现为 trait 默认 no-op（QuickJS 降级）——resolver
        // resolve 后 Promise 永不 resolve，fetch/timer/observer 异步回调全失效。
        // 镜像 V8：执行 shim 的 __zwResolveCallback resolve pending Promise。
        let id_lit = js_string_literal(id);
        let result_lit = js_string_literal(result);
        let js = format!("if(globalThis.__zwResolveCallback){{__zwResolveCallback({id_lit},{result_lit});}}");
        let _ = self.execute(&js);
    }
    fn resolve_async_callbacks_batch(&mut self, items: &[(String, String)]) {
        if items.is_empty() {
            return;
        }
        // t-p103 D2-1（返修）：原生逐条 call + 每条后 drain job queue——字符串批
        // （单脚本连调 N 次 + execute 末统一 drain）会让后一条 macrotask 级 resolve
        // 抢在前一条的 .then 微任务前执行，违反 HTML 事件循环「task 完成后执行
        // microtask checkpoint 整链排空」语义（event_loop_mixed_async_order_r2953
        // 实测红）。逐条 call + checkpoint 与逐次 execute 逐跳语义精确一致，
        // 仅省每跳脚本编译（风暴 ~2 万跳的收益本体）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#perform-a-microtask-checkpoint
        if self.config.persistent_context {
            // 无持久上下文 = shim 必然未注入，整批 no-op（字符串版外层守卫等价）。
            let Some(persistent) = self.context.as_ref() else {
                return;
            };
            let deadline = self.timeout_deadline.clone();
            let timeout_ms = self.config.timeout_ms;
            persistent.with(|ctx| Self::resolve_batch_in_ctx(&ctx, items, timeout_ms, &deadline));
        } else {
            let Ok(ctx) = rquickjs::Context::full(&self.runtime) else {
                return;
            };
            let deadline = self.timeout_deadline.clone();
            let timeout_ms = self.config.timeout_ms;
            ctx.with(|ctx| Self::resolve_batch_in_ctx(&ctx, items, timeout_ms, &deadline));
        }
    }

    fn execute_json(&mut self, code: &str) -> Result<ScriptResult, ScriptError> {
        QuickJSSandbox::execute_json(self, code)
    }
    fn register_callback(&mut self, name: &str, callback: Box<dyn Fn(&[String]) -> String + Send + Sync>) {
        QuickJSSandbox::register_callback(self, name, callback)
    }
    fn set_timeout_ms(&mut self, timeout_ms: u64) {
        QuickJSSandbox::set_timeout_ms(self, timeout_ms)
    }
    fn set_long_task_observer(&mut self, observer: Option<crate::LongTaskObserver>) {
        QuickJSSandbox::set_long_task_observer(self, observer)
    }
    fn reset_context(&mut self) {
        QuickJSSandbox::reset_context(self)
    }
    fn config(&self) -> &SandboxConfig {
        &self.config
    }
    /// js-dom goal M6 S0q：QuickJS 原生绑定 escape-hatch（镜像 V8 `install_native_bindings`）。
    ///
    /// 进入持久 Context（`persistent_context: true` 时与 `execute` 共享同一 Context，
    /// installer 安装的全局工厂/Accessor 对后续 `execute` 可见；false 时新建临时 Context
    /// ——与 V8 版「无持久 context 返 false」语义一致，绑定不可见即报 false）。
    fn install_native_bindings_quickjs(&mut self, installer: Box<dyn FnOnce(&rquickjs::Ctx)>) -> bool {
        if !self.config.persistent_context {
            // 非持久模式：临时 Context 安装即丢（execute 会新建）→ 绑定不可见，如实报 false。
            return false;
        }
        if self.context.is_none() {
            let Ok(ctx) = rquickjs::Context::full(&self.runtime) else {
                return false;
            };
            self.context = Some(ctx);
        }
        let persistent = self.context.as_ref().expect("context created above");
        persistent.with(|ctx| installer(&ctx));
        true
    }
}

impl Default for QuickJSSandbox {
    fn default() -> Self {
        Self::new().expect("failed to create QuickJS sandbox")
    }
}

#[cfg(test)]
mod tests {

    /// s369 execute_classic 契约守卫（QuickJS 腿镜像 V8 run_catch_face）：GDI 体前
    /// var/fn、catch 序 `[catch 同步, 体内微任务, load 微任务]`、`__zw_e` 跑后即删。
    #[test]
    fn test_execute_classic_gdi_catch_order_s369_quickjs() {
        let mut sandbox = QuickJSSandbox::with_config(crate::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute("globalThis.__zwSeq='';").unwrap();
        let exec = sandbox.execute_classic(
            "var gv = 41;\nPromise.resolve().then(function(){__zwSeq += 'body;';});\nthrow new TypeError('boom-qjs');",
            "__zwSeq += 'catch;';Promise.resolve().then(function(){__zwSeq += 'load;';});",
        );
        let err = exec.expect_err("抛错返 Err");
        assert!(err.to_string().contains("boom-qjs"), "Err 文本保真: {err}");
        assert_eq!(
            sandbox.execute("globalThis.gv").unwrap().value,
            "41",
            "GDI：var 全局绑定体前建立（JS_EVAL_TYPE_GLOBAL）"
        );
        assert_eq!(
            sandbox.execute("globalThis.__zwSeq").unwrap().value,
            "catch;body;load;",
            "序契约：catch 同步先于 job 排空，体内微任务先于 load 微任务"
        );
        assert_eq!(
            sandbox.execute("typeof globalThis.__zw_e").unwrap().value,
            "undefined",
            "__zw_e 跑后即删（delete 片）"
        );
    }
    use super::*;

    #[test]
    fn test_resolve_async_callbacks_batch_order_and_isolation() {
        // t-p103 D2-1：批决议保序 + 逐条隔离（release renderer 走 QuickJS 路径，
        // 行为面必须钉）；空批 no-op。
        let config = SandboxConfig {
            persistent_context: true,
            ..Default::default()
        };
        let mut sandbox = QuickJSSandbox::with_config(config).unwrap();
        // 批方法在 Sandbox trait 上（QuickJS 无 inherent 版），测试内显式导入。
        use crate::Sandbox;
        sandbox
            .execute(
                "globalThis.__resolved = [];
                 globalThis.__zwResolveCallback = function(id, result) {
                     if (id === 'boom') { throw new Error('sentinel'); }
                     globalThis.__resolved.push(id + '=' + result);
                 };",
            )
            .unwrap();
        sandbox.resolve_async_callbacks_batch(&[]);
        sandbox.resolve_async_callbacks_batch(&[
            ("a".to_string(), "1".to_string()),
            ("boom".to_string(), "x".to_string()),
            ("c".to_string(), "3".to_string()),
        ]);
        let r = sandbox.execute("globalThis.__resolved.join(',')").unwrap();
        assert_eq!(r.value, "a=1,c=3");
        // 沙箱仍可用（批内异常被隔离，无遗留异常态）。
        let r = sandbox.execute("1 + 1").unwrap();
        assert_eq!(r.value, "2");
    }

    #[test]
    fn test_resolve_batch_lookup_under_timeout_p103() {
        // t-p103 返修 DEF-2：批路径首次 `__zwResolveCallback` 属性查找也须在超时
        // 保护内——页面可把 shim 全局重定义为自旋 getter，无保护的 globals().get
        // 在零超时窗执行任意 JS（interrupt handler 读到 deadline=None 恒放行）。
        // 修复后查找前装载 TimeoutGuard，getter 被中断、批整体返回，沙箱可复用。
        let config = SandboxConfig {
            persistent_context: true,
            timeout_ms: 500,
            ..Default::default()
        };
        let mut sandbox = QuickJSSandbox::with_config(config).unwrap();
        use crate::Sandbox;
        sandbox
            .execute("globalThis.__zwResolveCallback = function(id, result) {};")
            .unwrap();
        sandbox
            .execute(
                "Object.defineProperty(globalThis, '__zwResolveCallback', {
                     get() { const t = Date.now(); while (Date.now() - t < 5000) {} },
                     configurable: true,
                 });",
            )
            .unwrap();
        let start = std::time::Instant::now();
        sandbox.resolve_async_callbacks_batch(&[("x".to_string(), "v".to_string())]);
        let elapsed = start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "自旋 getter 须被超时中断而非跑满 5s: {elapsed:?}"
        );
        // 沙箱可复用（中断异常已被取走，无滞留态）。
        let r = sandbox.execute("1 + 1").unwrap();
        assert_eq!(r.value, "2");
    }

    #[test]
    fn test_resolve_batch_per_item_timeout_isolation_p103() {
        // t-p103 返修 TV-2：批内每跳独立装载 TimeoutGuard（arm 每次重设
        // deadline = now + timeout_ms）——批 [正常, 自旋, 正常] 须整体在超时窗内
        // 返回，自旋条目被中断，其余条目照常执行、沙箱不受污染。
        // 与 DEF-2 测试互补：DEF-2 钉首查保护，本条钉循环内每跳保护。
        let config = SandboxConfig {
            persistent_context: true,
            timeout_ms: 500,
            ..Default::default()
        };
        let mut sandbox = QuickJSSandbox::with_config(config).unwrap();
        use crate::Sandbox;
        sandbox
            .execute(
                "globalThis.__resolved = [];
                 globalThis.__zwResolveCallback = function(id) {
                     if (id === 'spin') { const t = Date.now(); while (Date.now() - t < 5000) {} }
                     globalThis.__resolved.push(id);
                 };",
            )
            .unwrap();
        let start = std::time::Instant::now();
        sandbox.resolve_async_callbacks_batch(&[
            ("a".to_string(), "1".to_string()),
            ("spin".to_string(), "x".to_string()),
            ("c".to_string(), "3".to_string()),
        ]);
        let elapsed = start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "自旋条目须被中断而非整批卡满 5s: {elapsed:?}"
        );
        // 自旋条目中断（push 未执行），同批其余条目不受阻断。
        let r = sandbox.execute("globalThis.__resolved.join(',')").unwrap();
        assert_eq!(r.value, "a,c");
        // 沙箱可复用（中断异常已被取走，无滞留态）。
        let r = sandbox.execute("1 + 1").unwrap();
        assert_eq!(r.value, "2");
    }

    #[test]
    fn test_resolve_batch_per_item_checkpoint_order_p103() {
        // t-p103 返修 TV-4：逐条 checkpoint 的 sandbox 层确定性断言——每条决议后
        // 本跳注册的 .then 微任务整链排空才处理下一跳（HTML 事件循环 checkpoint
        // 语义，event_loop_mixed_async_order_r2953 同型回归下沉到 sandbox 层）。
        // 被否决的批末统一 drain 形态会得到 id1,id2,id1m1,id2m1（item2 的 resolve
        // 抢在 item1 的 .then 前，判别）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#perform-a-microtask-checkpoint
        let config = SandboxConfig {
            persistent_context: true,
            ..Default::default()
        };
        let mut sandbox = QuickJSSandbox::with_config(config).unwrap();
        use crate::Sandbox;
        sandbox
            .execute(
                "globalThis.__ords = [];
                 globalThis.__zwResolveCallback = function(id) {
                     globalThis.__ords.push(id);
                     Promise.resolve().then(function() { globalThis.__ords.push(id + 'm1'); });
                 };",
            )
            .unwrap();
        sandbox.resolve_async_callbacks_batch(&[
            ("id1".to_string(), "v".to_string()),
            ("id2".to_string(), "v".to_string()),
        ]);
        let r = sandbox.execute("globalThis.__ords.join(',')").unwrap();
        assert_eq!(r.value, "id1,id1m1,id2,id2m1");
    }

    #[test]
    fn test_sandbox_creation() {
        let sandbox = QuickJSSandbox::new().unwrap();
        assert_eq!(sandbox.config().heap_limit, 0);
        assert_eq!(sandbox.config().timeout_ms, 0);
    }

    #[test]
    fn test_sandbox_with_config() {
        let config = SandboxConfig {
            heap_limit: 1024 * 1024,
            timeout_ms: 5000,
            persistent_context: false,
            ..Default::default()
        };
        let sandbox = QuickJSSandbox::with_config(config).unwrap();
        assert_eq!(sandbox.config().heap_limit, 1024 * 1024);
    }

    #[test]
    fn test_sandbox_default() {
        let sandbox = QuickJSSandbox::default();
        assert_eq!(sandbox.config().heap_limit, 0);
    }

    #[test]
    fn test_reset_context_clears_persistent_page_state_but_keeps_callbacks() {
        let config = SandboxConfig {
            persistent_context: true,
            ..Default::default()
        };
        let mut sandbox = QuickJSSandbox::with_config(config).unwrap();
        sandbox.register_callback("host_value", Box::new(|_| "ok".to_string()));
        sandbox.execute("globalThis.old_page = 42; host_value()").unwrap();

        sandbox.reset_context();

        assert_eq!(
            sandbox.execute("typeof globalThis.old_page").unwrap().value,
            "undefined"
        );
        assert_eq!(sandbox.execute("host_value()").unwrap().value, "ok");
    }

    #[test]
    fn test_execute_simple() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("1 + 1").unwrap();
        assert_eq!(result.value, "2");
        assert!(result.execution_time_ms >= 0.0);
    }

    #[test]
    fn test_execute_string() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("'hello' + ' ' + 'world'").unwrap();
        assert_eq!(result.value, "hello world");
    }

    #[test]
    fn test_execute_empty_script() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("");
        assert!(result.is_err());
        if let Err(ScriptError::InvalidInput(_)) = result {
            // 预期
        } else {
            panic!("expected InvalidInput, got: {:?}", result);
        }
    }

    #[test]
    fn test_execute_whitespace_only() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("   \n\t  ");
        assert!(result.is_err());
    }

    #[test]
    fn test_compile_error() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("function(");
        assert!(result.is_err());
        // QuickJS 可能返回 CompileError 或 RuntimeError，取决于版本
        match result {
            Err(ScriptError::CompileError(_)) | Err(ScriptError::RuntimeError(_)) => {
                // 两种都可接受
            }
            _ => panic!("expected compile or runtime error, got: {:?}", result),
        }
    }

    #[test]
    fn test_runtime_error() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("undefined_function()");
        assert!(result.is_err());
        if let Err(ScriptError::RuntimeError(_)) = result {
            // 预期
        } else {
            panic!("expected RuntimeError, got: {:?}", result);
        }
    }

    #[test]
    fn test_state_isolation() {
        let mut sandbox = QuickJSSandbox::new().unwrap();

        let r1 = sandbox.execute("var x = 42; x").unwrap();
        assert_eq!(r1.value, "42");

        // 变量 x 不应在第二次执行中存在（新 Context）
        let r2 = sandbox.execute("typeof x").unwrap();
        assert_eq!(r2.value, "undefined");
    }

    #[test]
    fn test_execute_json_object() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute_json("({a: 1, b: 'hello'})").unwrap();
        assert!(result.value.contains("\"a\""));
        assert!(result.value.contains("1"));
    }

    #[test]
    fn test_execute_json_array() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute_json("[1, 2, 3]").unwrap();
        assert_eq!(result.value, "[1,2,3]");
    }

    #[test]
    fn test_execute_json_null() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute_json("null").unwrap();
        assert_eq!(result.value, "null");
    }

    #[test]
    fn test_execute_json_string() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute_json("'test'").unwrap();
        assert_eq!(result.value, "\"test\"");
    }

    #[test]
    fn test_es6_arrow_functions() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("[1,2,3].map(x => x * 2).join(',')").unwrap();
        assert_eq!(result.value, "2,4,6");
    }

    #[test]
    fn test_es6_template_strings() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("`hello ${'world'}`").unwrap();
        assert_eq!(result.value, "hello world");
    }

    #[test]
    fn test_es6_destructuring() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("var [a, b] = [1, 2]; a + b").unwrap();
        assert_eq!(result.value, "3");
    }

    #[test]
    fn test_es6_spread() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("var a = [1,2]; var b = [...a, 3]; b.length").unwrap();
        assert_eq!(result.value, "3");
    }

    #[test]
    fn test_json_builtin() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("JSON.stringify({key: 'value'})").unwrap();
        assert!(result.value.contains("key"));
    }

    #[test]
    fn test_math_builtin() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("Math.floor(3.7)").unwrap();
        assert_eq!(result.value, "3");
    }

    #[test]
    fn test_array_methods() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("[5,3,8,1].sort().join('-')").unwrap();
        assert_eq!(result.value, "1-3-5-8");
    }

    #[test]
    fn test_class_syntax() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox
            .execute("class Foo { bar() { return 99; } }; new Foo().bar()")
            .unwrap();
        assert_eq!(result.value, "99");
    }

    #[test]
    fn test_map_set() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("var m = new Map(); m.set('a', 1); m.get('a')").unwrap();
        assert_eq!(result.value, "1");
    }

    #[test]
    fn test_symbol() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("typeof Symbol('test')").unwrap();
        assert_eq!(result.value, "symbol");
    }

    #[test]
    fn test_for_of() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("var s = 0; for (var x of [1,2,3]) s += x; s").unwrap();
        assert_eq!(result.value, "6");
    }

    #[test]
    fn test_quickjs_version() {
        let version = QuickJSSandbox::quickjs_version();
        assert!(version.contains("QuickJS"));
    }

    #[test]
    fn test_execution_time_measured() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox
            .execute("var s = 0; for (var i = 0; i < 10000; i++) s += i; s")
            .unwrap();
        assert!(result.execution_time_ms >= 0.0);
        assert!(
            result.execution_time_ms < 5000.0,
            "execution took too long: {}ms",
            result.execution_time_ms
        );
    }

    #[test]
    fn test_large_string_concatenation() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox
            .execute("var s = ''; for (var i = 0; i < 1000; i++) s += 'x'; s.length")
            .unwrap();
        assert_eq!(result.value, "1000");
    }

    #[test]
    fn test_nested_objects() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute_json("({a: {b: {c: 42}}})").unwrap();
        assert!(result.value.contains("42"));
    }

    #[test]
    fn test_default_parameters() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("function f(x = 10) { return x; }; f()").unwrap();
        assert_eq!(result.value, "10");
    }

    #[test]
    fn test_rest_parameters() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox
            .execute("function f(...args) { return args.length; }; f(1,2,3)")
            .unwrap();
        assert_eq!(result.value, "3");
    }

    #[test]
    fn test_static_methods() {
        let mut sandbox = QuickJSSandbox::new().unwrap();
        let result = sandbox.execute("Object.keys({a: 1, b: 2}).length").unwrap();
        assert_eq!(result.value, "2");
    }

    #[test]
    fn test_multiple_sandboxes_isolated() {
        let mut s1 = QuickJSSandbox::new().unwrap();
        let mut s2 = QuickJSSandbox::new().unwrap();

        let r1 = s1.execute("42").unwrap();
        let r2 = s2.execute("'hello'").unwrap();

        assert_eq!(r1.value, "42");
        assert_eq!(r2.value, "hello");
    }

    #[test]
    fn test_register_callback_invokable() {
        // 2026-08-08 调试：回调安装后能否在 JS 中调用（shim setTimeout 的
        // __zw_setTimeout 走 host 回调，调用失败会被 shim try-catch 吞掉回退同步）。
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.register_callback("__zw_probe_cb", Box::new(|args| format!("cb:{}", args.join(","))));
        // 1. 全局函数存在？
        let t = sandbox.execute("typeof __zw_probe_cb").unwrap();
        assert_eq!(t.value, "function", "callback should be installed on globals");
        // 2. 调用成功？
        let r = sandbox.execute("__zw_probe_cb('a','b')").unwrap();
        assert_eq!(r.value, "cb:a,b", "callback should be invokable");
        // 3. 持久上下文下跨 execute 仍可调用
        let r2 = sandbox.execute("__zw_probe_cb('x')").unwrap();
        assert_eq!(r2.value, "cb:x");
    }

    // ── t8p（webview deterministic replay 二次方退化根因）：同名重注册须替换不累积 ──
    // 宿主每次脚本执行都全量重注册回调面（webview execute_dom_script 每脚本两遍
    // register_dom_callbacks）；不去重时 `callbacks` 随脚本数无界增长，install_callbacks
    // 每次按注册史全量重装 O(n)、整页脚本累计 O(n²)（445 脚本后单脚本 ~1s，replay
    // 测试挂死）。修前 callbacks.len() 随注册次数线性增长，本钉红态可判别。

    #[test]
    fn test_register_callback_same_name_replaces_not_accumulates() {
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.register_callback("__zw_pin", Box::new(|_| "first".to_string()));
        // 同名重注册 50 次 + 一个不同名回调：表不得累积。
        for i in 0..50 {
            let tag = format!("v{i}");
            sandbox.register_callback("__zw_pin", Box::new(move |_| tag.clone()));
        }
        sandbox.register_callback("__zw_other", Box::new(|_| "other".to_string()));
        assert_eq!(sandbox.callbacks.len(), 2, "同名重注册去重（修前 51+）");
        // 最后注册者胜 + 其他回调不受影响。
        let latest = sandbox.execute("__zw_pin()").unwrap();
        assert_eq!(latest.value, "v49");
        let other = sandbox.execute("__zw_other()").unwrap();
        assert_eq!(other.value, "other");
    }

    // ── R3400：QuickJS set_timeout_ms 须被 execute/execute_json 强制执行（SEC-13 对称）──
    // 修复前：set_timeout_ms 是静默 no-op，`while(true){}` 永久挂死（无 interrupt handler）。
    // 修复后：interrupt handler 到期抛 uncatchable 异常 → ScriptError::Timeout。

    #[test]
    fn test_timeout_interrupts_dead_loop_r3400() {
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            timeout_ms: 500,
            ..Default::default()
        })
        .unwrap();
        let start = std::time::Instant::now();
        let result = sandbox.execute("while(true){}");
        let elapsed = start.elapsed();
        assert!(
            matches!(result, Err(crate::ScriptError::Timeout(_))),
            "死循环应被超时中断为 Timeout，实际: {result:?}"
        );
        // 应在 ~timeout_ms 附近返回，远低于 5s（修复前永久挂死）。
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "超时应及时生效（耗时 {elapsed:?}），R3400 回归"
        );
    }

    #[test]
    fn test_timeout_json_interrupts_dead_loop_r3400() {
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            timeout_ms: 500,
            ..Default::default()
        })
        .unwrap();
        let start = std::time::Instant::now();
        let result = sandbox.execute_json("while(true){}");
        let elapsed = start.elapsed();
        assert!(
            matches!(result, Err(crate::ScriptError::Timeout(_))),
            "execute_json 死循环应被超时中断为 Timeout，实际: {result:?}"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "execute_json 超时应及时生效（耗时 {elapsed:?}），R3400 回归"
        );
    }

    #[test]
    fn test_set_timeout_ms_dynamic_then_interrupt_r3400() {
        // 默认无超时（timeout_ms=0）→ 正常快速返回；set_timeout_ms 后 → 超时中断。
        let mut sandbox = QuickJSSandbox::new().unwrap();
        sandbox.set_timeout_ms(400);
        let start = std::time::Instant::now();
        let result = sandbox.execute("while(true){}");
        assert!(
            matches!(result, Err(crate::ScriptError::Timeout(_))),
            "set_timeout_ms 后死循环应被中断，实际: {result:?}"
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
    }

    #[test]
    fn test_no_timeout_zero_ms_does_not_interrupt_r3400() {
        // timeout_ms=0 = 无超时，正常快速脚本不受影响（回归保护：handler 不误伤）。
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            timeout_ms: 0,
            ..Default::default()
        })
        .unwrap();
        let r = sandbox.execute("var s=0; for(var i=0;i<1000;i++) s+=i; s").unwrap();
        assert_eq!(r.value, "499500");
    }

    #[test]
    fn test_timeout_recovers_for_next_execute_r3400() {
        // 超时中断后 deadline 被 guard Drop 清除——下一次正常脚本可执行
        //（防 interrupt handler 残留 deadline 误伤后续 execute）。
        let mut sandbox = QuickJSSandbox::with_config(SandboxConfig {
            timeout_ms: 300,
            ..Default::default()
        })
        .unwrap();
        // 触发超时。
        let _ = sandbox.execute("while(true){}");
        // 清除超时，正常脚本应成功执行。
        sandbox.set_timeout_ms(0);
        let r = sandbox.execute("1 + 1").unwrap();
        assert_eq!(r.value, "2", "超时后 deadline 须清除，后续 execute 不受误伤");
    }
}
