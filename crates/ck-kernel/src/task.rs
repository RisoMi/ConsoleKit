//! 长任务基础设施（方案 §4.1 TaskCenter）：
//! 扫描 / 同步类长任务的统一进度与取消协议，进度走 EventBus（F-03 进度栈的数据源）。
//! topic 约定：`task.progress` / `task.done` / `task.failed`。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;

use crate::error::KernelError;
use crate::events::EventBus;

/// 任务执行上下文：job 通过它上报进度 / 查询取消
pub struct TaskContext {
    id: u64,
    domain: String,
    title: String,
    total: u64,
    bus: Arc<EventBus>,
    cancelled: Arc<AtomicBool>,
}

impl TaskContext {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// 上报进度 → `task.progress`（逐宿主 done/total 的统一通道）
    pub fn report(&self, done: u64) {
        self.bus.publish(
            "task.progress",
            &serde_json::json!({
                "taskId": self.id,
                "domain": self.domain,
                "title": self.title,
                "done": done,
                "total": self.total,
            }),
        );
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskSnapshot {
    pub id: u64,
    pub domain: String,
    pub title: String,
    pub total: u64,
}

pub struct TaskCenter {
    bus: Arc<EventBus>,
    next: AtomicU64,
    tasks: Arc<Mutex<HashMap<u64, TaskSnapshot>>>,
    cancelled: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
}

impl TaskCenter {
    pub fn new(bus: Arc<EventBus>) -> Self {
        Self {
            bus,
            next: AtomicU64::new(0),
            tasks: Arc::new(Mutex::new(HashMap::new())),
            cancelled: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 派发长任务：job 在独立线程执行；完成 / 失败自动发事件并摘除
    pub fn spawn<F>(&self, domain: &str, title: &str, total: u64, job: F) -> u64
    where
        F: FnOnce(&TaskContext) -> Result<serde_json::Value, KernelError> + Send + 'static,
    {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        let ctx = TaskContext {
            id,
            domain: domain.to_string(),
            title: title.to_string(),
            total,
            bus: self.bus.clone(),
            cancelled: cancelled.clone(),
        };

        self.tasks.lock().insert(
            id,
            TaskSnapshot {
                id,
                domain: domain.to_string(),
                title: title.to_string(),
                total,
            },
        );
        self.cancelled.lock().insert(id, cancelled.clone());

        let bus = self.bus.clone();
        let tasks = self.tasks.clone();
        let cancelled_map = self.cancelled.clone();
        std::thread::spawn(move || {
            let result = job(&ctx);
            tasks.lock().remove(&id);
            cancelled_map.lock().remove(&id);
            match result {
                Ok(value) => bus.publish(
                    "task.done",
                    &serde_json::json!({
                        "taskId": id,
                        "domain": ctx.domain,
                        "title": ctx.title,
                        "result": value,
                    }),
                ),
                Err(err) => bus.publish(
                    "task.failed",
                    &serde_json::json!({
                        "taskId": id,
                        "domain": ctx.domain,
                        "title": ctx.title,
                        "error": err.to_string(),
                    }),
                ),
            }
        });
        id
    }

    /// 请求取消；job 通过 is_cancelled() 感知
    pub fn cancel(&self, id: u64) -> bool {
        match self.cancelled.lock().get(&id) {
            Some(flag) => {
                flag.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }
    pub fn active(&self) -> Vec<TaskSnapshot> {
        self.tasks.lock().values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn progress_and_completion_flow() {
        let bus = Arc::new(EventBus::new());
        let (tx, rx) = mpsc::channel::<String>();
        bus.subscribe_all(Box::new(move |topic, payload| {
            tx.send(format!("{topic}:{}", payload)).unwrap();
        }));
        let center = TaskCenter::new(bus);

        let tid = center.spawn("command", "测试任务", 2, |ctx| {
            ctx.report(1);
            assert!(!ctx.is_cancelled());
            ctx.report(2);
            Ok(serde_json::json!({"ok": true}))
        });

        // 等完成事件（最多 2s）
        let mut saw_progress = false;
        let mut saw_done = false;
        for _ in 0..200 {
            if let Ok(msg) = rx.recv_timeout(std::time::Duration::from_millis(10)) {
                if msg.starts_with("task.progress") {
                    saw_progress = true;
                }
                if msg.starts_with("task.done") && msg.contains("ok") {
                    saw_done = true;
                }
            }
            if saw_progress && saw_done {
                break;
            }
        }
        assert!(saw_progress, "progress event missing");
        assert!(saw_done, "done event missing");
        assert!(center.active().iter().all(|t| t.id != tid), "task must be removed");
    }
}
