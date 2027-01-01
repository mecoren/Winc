//! 文件本地历史（保存前快照）：每次覆盖保存前把磁盘旧内容快照到应用数据目录
//! `file-history/`，用于「历史版本」对比、恢复与清空。
//!
//! 布局与 qraft 一致：以路径 SHA-256 前 16 位 hex 分桶，桶内每版 `<epoch_ms>.snap`
//! 与一个 `meta.json`，每桶保留最近 20 份；所有失败不阻塞保存主链路。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 每个文件保留的最近快照份数。
pub const MAX_SNAPSHOTS_PER_FILE: usize = 20;

/// 单条快照元数据（按保存时间倒序返回）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileSnapshotMeta {
    /// 快照 id（桶内文件名，不含扩展名）：保存时刻的 epoch 毫秒。
    pub id: String,
    /// 保存发生时刻（epoch 毫秒）。
    pub saved_at_ms: u64,
    /// 快照时的磁盘内容字节数。
    pub original_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct BucketMeta {
    versions: Vec<FileSnapshotMeta>,
}

/// 文件本地历史存储。
#[derive(Debug, Clone)]
pub struct FileHistoryStore {
    root: PathBuf,
}

impl FileHistoryStore {
    /// 以指定根目录构造（生产为应用状态目录下的 `file-history/`）。
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// 存储根目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 路径归一化后哈希取前 16 位 hex，避免 Windows/Unix 分隔符与大小写产生双桶。
    fn bucket_name(path: &Path) -> String {
        use std::fmt::Write as _;
        let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
        let digest = Sha256::digest(normalized.as_bytes());
        let mut name = String::with_capacity(16);
        for byte in digest.iter().take(8) {
            let _ = write!(name, "{byte:02x}");
        }
        name
    }

    fn bucket_dir(&self, path: &Path) -> PathBuf {
        self.root.join(Self::bucket_name(path))
    }

    /// 保存前把 `source`（磁盘上的旧文件）拷贝入桶并更新元数据；文件不存在时 no-op。
    ///
    /// # Errors
    ///
    /// 读取或写入快照文件失败时返回对应 IO 错误。
    pub fn snapshot_before_write(&self, source: &Path, now_ms: u64) -> std::io::Result<()> {
        let Ok(meta) = fs::metadata(source) else {
            return Ok(());
        };
        if !meta.is_file() {
            return Ok(());
        }
        let dir = self.bucket_dir(source);
        fs::create_dir_all(&dir)?;
        let snap_path = dir.join(format!("{now_ms}.snap"));
        fs::copy(source, &snap_path)?;
        let bytes = meta.len();
        let mut bucket = Self::load_bucket(&dir);
        let id = now_ms.to_string();
        bucket.versions.retain(|version| version.id != id);
        bucket.versions.push(FileSnapshotMeta {
            id,
            saved_at_ms: now_ms,
            original_bytes: bytes,
        });
        bucket.versions.sort_by(|a, b| {
            b.saved_at_ms
                .cmp(&a.saved_at_ms)
                .then_with(|| b.id.cmp(&a.id))
        });
        while bucket.versions.len() > MAX_SNAPSHOTS_PER_FILE {
            if let Some(oldest) = bucket.versions.pop() {
                let _ = fs::remove_file(dir.join(format!("{}.snap", oldest.id)));
            }
        }
        Self::save_bucket(&dir, &bucket)
    }

    /// 列出某文件的全部快照（新 → 旧）；无桶或损坏时返回空。
    #[must_use]
    pub fn list_snapshots(&self, path: &Path) -> Vec<FileSnapshotMeta> {
        let dir = self.bucket_dir(path);
        if !dir.is_dir() {
            return Vec::new();
        }
        Self::load_bucket(&dir).versions
    }

    /// 读取指定快照的原始字节。
    ///
    /// # Errors
    ///
    /// 快照标识非法、不存在或读取失败时返回 IO 错误。
    pub fn read_snapshot(&self, path: &Path, snapshot_id: &str) -> std::io::Result<Vec<u8>> {
        if snapshot_id.is_empty() || !snapshot_id.chars().all(|ch| ch.is_ascii_digit()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid snapshot id",
            ));
        }
        let dir = self.bucket_dir(path);
        let versions = Self::load_bucket(&dir).versions;
        if !versions.iter().any(|version| version.id == snapshot_id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "snapshot not found",
            ));
        }
        fs::read(dir.join(format!("{snapshot_id}.snap")))
    }

    /// 清空某文件的全部快照。
    ///
    /// # Errors
    ///
    /// 删除桶目录失败时返回 IO 错误。
    pub fn clear_snapshots(&self, path: &Path) -> std::io::Result<()> {
        let dir = self.bucket_dir(path);
        if !dir.exists() {
            return Ok(());
        }
        fs::remove_dir_all(dir)
    }

    fn load_bucket(dir: &Path) -> BucketMeta {
        fs::read_to_string(dir.join("meta.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save_bucket(dir: &Path, meta: &BucketMeta) -> std::io::Result<()> {
        let tmp = dir.join("meta.json.tmp");
        let target = dir.join("meta.json");
        fs::write(
            &tmp,
            serde_json::to_vec(meta).map_err(std::io::Error::other)?,
        )?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        fs::rename(&tmp, &target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(tag: &str) -> (PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("winc-file-history-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create root");
        let file = root.join("note.txt");
        (root.join("history"), file)
    }

    #[test]
    fn snapshot_lifecycle_list_read_and_clear() {
        let (root, path) = setup("lifecycle");
        let store = FileHistoryStore::new(root.clone());
        store
            .snapshot_before_write(&path, 1_000)
            .expect("missing file");
        assert!(store.list_snapshots(&path).is_empty());

        fs::write(&path, "v1").expect("write v1");
        store.snapshot_before_write(&path, 2_000).expect("snap v1");
        fs::write(&path, "v2").expect("write v2");
        store.snapshot_before_write(&path, 3_000).expect("snap v2");
        let versions = store.list_snapshots(&path);
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].id, "3000");
        assert_eq!(versions[0].original_bytes, 2);
        assert_eq!(store.read_snapshot(&path, "2000").expect("read v1"), b"v1");
        assert!(store.read_snapshot(&path, "../x").is_err());
        assert!(store.read_snapshot(&path, "9999").is_err());
        store.clear_snapshots(&path).expect("clear");
        assert!(store.list_snapshots(&path).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn snapshots_are_capped_at_twenty_and_same_millisecond_replaces() {
        let (root, path) = setup("cap");
        let store = FileHistoryStore::new(root.clone());
        for index in 0..25 {
            fs::write(&path, format!("v{index}")).expect("write");
            store
                .snapshot_before_write(&path, 1_000 + index)
                .expect("snap");
        }
        let versions = store.list_snapshots(&path);
        assert_eq!(versions.len(), MAX_SNAPSHOTS_PER_FILE);
        assert_eq!(versions[0].saved_at_ms, 1_024);
        assert_eq!(versions[19].saved_at_ms, 1_005);
        store.snapshot_before_write(&path, 1_024).expect("same ms");
        assert_eq!(store.list_snapshots(&path).len(), MAX_SNAPSHOTS_PER_FILE);
        let _ = fs::remove_dir_all(root);
    }
}
