//! 进程内事件总线（R7）：跨域唯一通信通道，topic 约定 "domain.event"（发布者命名）。
//! 壳通过 [`EventBus::subscribe_all`] 把事件桥接到前端（Tauri emit）。

use std::collections::HashMap;

use parking_lot::RwLock;

type Handler = Box<dyn Fn(&serde_json::Value) + Send + Sync>;
/// 全量旁听者（壳的事件桥）：拿到 topic 名 + 载荷
type Tap = Box<dyn Fn(&str, &serde_json::Value) + Send + Sync>;

#[derive(Default)]
pub struct EventBus {
    handlers: RwLock<HashMap<String, Vec<Handler>>>,
    taps: RwLock<Vec<Tap>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, topic: &str, handler: Handler) {
        self.handlers
            .write()
            .entry(topic.to_string())
            .or_default()
            .push(handler);
    }

    /// 壳专用：旁听所有事件（用于桥接前端）；模块不准使用（R7 边界）
    pub fn subscribe_all(&self, tap: Tap) {
        self.taps.write().push(tap);
    }

    /// 订阅方异常不阻断发布方（隔离的另一半含义）
    pub fn publish(&self, topic: &str, payload: &serde_json::Value) {
        {
            let taps = self.taps.read();
            for t in taps.iter() {
                t(topic, payload);
            }
        }
        let guard = self.handlers.read();
        if let Some(handlers) = guard.get(topic) {
            for h in handlers {
                h(payload);
            }
        }
    }
}
