//! 工具箱统一执行历史的记录与清理。

use super::*;
use std::time::Duration;
use winc_toolkit::history::{self, HistoryEntry};

impl App {
    /// 记录一次成功执行；预览截断与条数上限由纯逻辑模块负责。
    pub(super) fn toolkit_record_execution_history(
        &mut self,
        tool: ToolId,
        input: &str,
        output: &str,
        elapsed: Duration,
    ) {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            });
        let duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        history::record(
            &mut self.toolkit.history,
            HistoryEntry::new(tool.id(), input, output, timestamp, duration_ms),
        );
    }

    /// 清空统一执行历史。
    #[allow(
        dead_code,
        reason = "统一历史面板在后续步骤接入，当前由测试与持久化使用"
    )]
    pub(crate) fn toolkit_clear_history(&mut self) {
        history::clear(&mut self.toolkit.history);
        prefs::schedule_save(self);
    }
}
