//! 工具会话的文件路径授权：仅允许用户在对话框或拖放中显式选择的路径及其目录子树。
//!
//! 与 qraft Tauri 壳的 `AuthorizedPaths` 语义一致：精确路径或已授权目录下的任意路径；按路径
//! 组件比较，避免 `C:\dir2` 误匹配 `C:\dir`。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// 当前工具会话已授权的路径集合。
#[derive(Debug, Default, Clone)]
pub struct AuthorizedPaths {
    roots: HashSet<PathBuf>,
}

impl AuthorizedPaths {
    /// 创建空的授权集合。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一个由用户选择或拖放的路径（文件或目录根）。
    pub fn authorize(&mut self, path: impl Into<PathBuf>) {
        self.roots.insert(path.into());
    }

    /// 撤销一个已授权路径。
    pub fn revoke(&mut self, path: &Path) {
        self.roots.remove(path);
    }

    /// 清空全部授权。
    pub fn clear(&mut self) {
        self.roots.clear();
    }

    /// 返回 `path` 是否被允许：精确匹配，或位于某个已授权目录的子树内。
    #[must_use]
    pub fn is_allowed(&self, path: &Path) -> bool {
        self.roots
            .iter()
            .any(|root| path == root.as_path() || path.starts_with(root))
    }

    /// 返回已授权根的数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.roots.len()
    }

    /// 是否没有任何授权路径。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_file_and_directory_subtree_are_allowed() {
        let mut auth = AuthorizedPaths::new();
        auth.authorize(r"C:\work\dir");
        assert!(auth.is_allowed(Path::new(r"C:\work\dir")));
        assert!(auth.is_allowed(Path::new(r"C:\work\dir\a.txt")));
        assert!(auth.is_allowed(Path::new(r"C:\work\dir\sub\b.txt")));
        assert!(!auth.is_allowed(Path::new(r"C:\work\dir2\a.txt")));
        assert!(!auth.is_allowed(Path::new(r"C:\work\other.txt")));
    }

    #[test]
    fn exact_file_does_not_authorize_siblings() {
        let mut auth = AuthorizedPaths::new();
        auth.authorize(r"C:\work\a.txt");
        assert!(auth.is_allowed(Path::new(r"C:\work\a.txt")));
        assert!(!auth.is_allowed(Path::new(r"C:\work\b.txt")));
        assert!(!auth.is_allowed(Path::new(r"C:\work\a.txt.bak")));
    }

    #[test]
    fn revoke_and_clear_remove_access() {
        let mut auth = AuthorizedPaths::new();
        auth.authorize(r"C:\work\dir");
        assert_eq!(auth.len(), 1);
        auth.revoke(Path::new(r"C:\work\dir"));
        assert!(auth.is_empty());
        assert!(!auth.is_allowed(Path::new(r"C:\work\dir\a.txt")));

        auth.authorize(r"C:\work\dir");
        auth.clear();
        assert!(auth.is_empty());
    }
}
