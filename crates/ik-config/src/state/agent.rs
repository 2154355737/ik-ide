//! Codex 面板布局的持久化；不记录聊天、草稿或运行中的任务。

use crate::Json;

/// Codex 面板的宽度、开关和最大化状态。面板停靠在编辑区右侧。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AgentPanel {
    /// 面板是否打开；仅在启用了 Agent 的本地项目中恢复。
    pub open: bool,
    /// 是否占满编辑区；关闭面板时清除。
    pub maximized: bool,
    /// 非最大化时的宽度（逻辑像素）；`None` 表示自动适应窗口。
    pub width: Option<f32>,
}

impl AgentPanel {
    pub(super) fn from_json(value: Option<&Json>) -> Self {
        let Some(value) = value.and_then(Json::as_object) else {
            return Self::default();
        };
        Self {
            open: value.get("open").and_then(Json::as_bool) == Some(true),
            maximized: value.get("maximized").and_then(Json::as_bool) == Some(true),
            width: value
                .get("width")
                .and_then(Json::as_number)
                .filter(|n| n.is_finite() && *n > 0.0 && *n <= f64::from(f32::MAX))
                .map(|n| n as f32),
        }
    }

    pub(super) fn to_json(self) -> Json {
        let mut fields = vec![
            ("open", Json::Bool(self.open)),
            ("maximized", Json::Bool(self.maximized)),
        ];
        if let Some(width) = self.width {
            fields.push(("width", Json::Number(f64::from(width))));
        }
        Json::object(fields)
    }
}
