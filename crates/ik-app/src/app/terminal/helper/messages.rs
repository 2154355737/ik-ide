//! 辅助进程消息的时间与标签归属。
use super::*;

/// 两个时刻中较早的；有一个为 `None` 时取另一个。
pub(super) fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// 消息需要换到哪个终端所在的栏；打开请求在窗口层处理，不切换终端栏。
pub(super) fn message_tab(message: &FromHelper) -> Option<u16> {
    match message {
        FromHelper::Hello { .. }
        | FromHelper::Event {
            event: Event::Open { .. },
            ..
        } => None,
        FromHelper::Frame { tab, .. }
        | FromHelper::OutputPreview { tab, .. }
        | FromHelper::History { tab, .. }
        | FromHelper::Event { tab, .. }
        | FromHelper::Blocks { tab, .. }
        | FromHelper::Process { tab, .. }
        | FromHelper::Exited { tab, .. }
        | FromHelper::Disconnected { tab }
        | FromHelper::Failed { tab, .. } => Some(*tab),
    }
}
