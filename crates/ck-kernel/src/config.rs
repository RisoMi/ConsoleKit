//! 配置存储（G-01：~/.consolekit/config.json 语义）。
//! R6：模块只能写 modules.<id>.* 键空间；kernel_/shell_ 与顶层键拒绝。

use std::path::{Path, PathBuf};

use parking_lot::RwLock;
use serde_json::{Map, Value};

use crate::error::KernelError;

const RESERVED_MODULES: &[&str] = &["kernel", "shell"];

pub struct ConfigStore {
    path: PathBuf,
    data: RwLock<Map<String, Value>>,
}

impl ConfigStore {
    pub fn open(path: &Path) -> Result<Self, KernelError> {
        let data = if path.exists() {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| KernelError::Config(format!("read {:?}: {e}", path.display())))?;
            serde_json::from_str::<Map<String, Value>>(&raw)
                .map_err(|e| KernelError::Config(format!("parse config: {e}")))?
        } else {
            Map::new()
        };
        Ok(Self {
            path: path.to_path_buf(),
            data: RwLock::new(data),
        })
    }

    pub fn get(&self, key_path: &str) -> Option<Value> {
        let mut cursor = Value::Object(self.data.read().clone());
        for seg in key_path.split('.') {
            cursor = cursor.get(seg)?.clone();
        }
        Some(cursor)
    }

    /// 模块写键：物理位置固定为 `modules.<module>.<key>`，写不进别处（R6）
    pub fn set_for_module(
        &self,
        module: &str,
        key: &str,
        value: Value,
    ) -> Result<(), KernelError> {
        if RESERVED_MODULES.contains(&module) {
            return Err(KernelError::ReservedKeySpace(module.into()));
        }
        let mut data = self.data.write();
        let modules = data
            .entry("modules".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let obj = modules
            .as_object_mut()
            .ok_or_else(|| KernelError::Config("modules is not an object".into()))?;
        let slot = obj
            .entry(module.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        slot.as_object_mut()
            .ok_or_else(|| KernelError::Config("module slot is not an object".into()))?
            .insert(key.to_string(), value);
        Ok(())
    }

    /// 壳自己的设置键空间（R6：保留键空间归 kernel/shell 所有，壳可写自己的）
    pub fn set_for_shell(&self, key: &str, value: Value) -> Result<(), KernelError> {
        let mut data = self.data.write();
        let slot = data
            .entry("shell".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        slot.as_object_mut()
            .ok_or_else(|| KernelError::Config("shell slot is not an object".into()))?
            .insert(key.to_string(), value);
        Ok(())
    }

    pub fn get_shell(&self, key: &str) -> Option<Value> {
        self.data
            .read()
            .get("shell")
            .and_then(|s| s.get(key))
            .cloned()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn save(&self) -> Result<(), KernelError> {
        let data = self.data.read();
        let json = serde_json::to_string_pretty(&*data)
            .map_err(|e| KernelError::Config(format!("serialize: {e}")))?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| KernelError::Config(format!("mkdir: {e}")))?;
        }
        std::fs::write(&self.path, json)
            .map_err(|e| KernelError::Config(format!("write {:?}: {e}", self.path.display())))?;
        Ok(())
    }
}
