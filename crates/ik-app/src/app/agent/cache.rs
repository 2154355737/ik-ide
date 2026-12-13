//! 会话持有的排版缓存数据；具体测量和绘制在 view 层实现。
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use cpui_render::Rect;
use ik_typeset::{Item, Memo};

use super::{TextBlock, TextHit, TextKey};

pub(crate) struct MarkdownLayout {
    pub(crate) height: f32,
    pub(crate) items: Vec<Item>,
    pub(crate) text: Rc<str>,
    pub(crate) hits: Rc<[TextHit]>,
    pub(crate) links: Vec<MarkdownLink>,
    pub(crate) headings: Vec<(u8, String, f32)>,
}

pub(crate) struct MarkdownLink {
    pub(crate) url: Arc<str>,
    pub(crate) rects: Vec<Rect>,
}

#[derive(Default)]
pub(crate) struct AgentMarkdown {
    pub(crate) key: u64,
    pub(crate) layouts: HashMap<String, Rc<MarkdownLayout>>,
    pub(crate) memo: Memo,
}

pub(crate) struct Plain {
    pub(crate) lines: Rc<[String]>,
    pub(crate) width: f32,
    pub(crate) selection: Option<TextBlock>,
}

pub(crate) struct RowEntry {
    pub(crate) signature: u64,
    pub(crate) touched: u64,
    pub(crate) row: Rc<Plain>,
}

#[derive(Default)]
pub(crate) struct AgentRows {
    pub(crate) environment: u64,
    pub(crate) generation: u64,
    pub(crate) rows: HashMap<TextKey, RowEntry>,
    #[cfg(test)]
    pub(crate) measured: usize,
    #[cfg(test)]
    pub(crate) total_measured: usize,
}
