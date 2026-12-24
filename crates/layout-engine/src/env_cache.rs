//! 布局热路径 env 开关的线程局部快照。
//!
//! `std::env::var` 在 Windows 上取全局环境锁并分配字符串；本模块对这些
//! 进程级 kill-switch 只读一次，热路径降为一次线程局部查表。

use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static FLAGS: RefCell<HashMap<(&'static str, bool), bool>> = RefCell::new(HashMap::new());
}

fn cached(name: &'static str, one: bool, read: impl FnOnce(Option<&str>) -> bool) -> bool {
    FLAGS.with(|flags| {
        if let Some(&v) = flags.borrow().get(&(name, one)) {
            return v;
        }
        let value = read(std::env::var(name).ok().as_deref());
        flags.borrow_mut().insert((name, one), value);
        value
    })
}

/// `ZW_<name>=0` 关闭、缺省开启的开关。
pub(crate) fn default_on(name: &'static str) -> bool {
    cached(name, false, |v| v != Some("0"))
}

/// `ZW_<name>=1` 开启、其余关闭的开关。
pub(crate) fn is_one(name: &'static str) -> bool {
    cached(name, true, |v| v == Some("1"))
}
