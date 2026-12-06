//! Document popover showing 态判定 —— 镜像 `modal.rs` 注入通道模式。
//!
//! 本模块为 [`super::Document`] 的「popover showing」面（HTML §6.12.1 popover
//! showing state；渲染规范 `menulist:not(:popover-open)` 关态 UA display 的开关）。
//! showing 态是运行时状态：只存在于 engine shim JS 的 top-layer 表
//! （`showPopover()`/`hidePopover()` 维护），DOM 序列化不携带 → gCS 代际槽与
//! render fresh-parse 的 Document 由注入通道落 [`super::Document::set_popover_showing`]。
//! UA 注入臂（style-system menulist 关态 display:none）消费本判定。
//!
//! 作为 `document` 模块的**子模块**，可访问 [`super::Document`] 的私有字段
//! （`popover_showing`）——Rust 隐私规则：私有项对定义模块及其后代可见。

use super::Document;
use crate::node::NodeId;

impl Document {
    /// popover showing 态判定（HTML §6.12.1
    /// https://html.spec.whatwg.org/multipage/popover.html#popover-showing-state）。
    ///
    /// 本节点在注入的 showing 集合中 → showing（集合由 shim `showPopover()`/
    /// `hidePopover()` 的真相源经注入通道落位）。未注入（静态解析路径）→ 非按
    /// showing：menulist（implicit popover，无 popover 内容属性）落关态 UA
    /// display:none；带 popover 属性元素关态 display 面独立挂账（刀168 注记）。
    pub fn is_popover_showing(&self, node: NodeId) -> bool {
        self.popover_showing.contains(&node)
    }
}
