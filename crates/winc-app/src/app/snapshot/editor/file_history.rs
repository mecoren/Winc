//! 文本编辑器本地文件历史：保存前快照、历史版本对话框、恢复与清空。

use super::*;
use crate::app::input::context_menu::{MenuCommand, MenuEntry, MenuTarget};
use crate::app::workspace::file_history::LocalHistoryLayout;
use winc_toolkit::file_history::FileHistoryStore;

fn click_layout(app: &mut App, target: impl Fn(&LocalHistoryLayout) -> Rect) {
    let dialog = app.overlays.local_history.as_ref().expect("历史版本对话框");
    let layout =
        LocalHistoryLayout::compute(app.layout.window, dialog.snapshots.len(), dialog.selected);
    let rect = target(&layout);
    app.press_local_history_dialog(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, false);
}

#[test]
fn save_snapshots_open_history_restore_and_clear() {
    let dir = sample_folder("local-history");
    let file = dir.join("note.txt");
    std::fs::write(&file, "v1\n").unwrap();
    let mut app = app_with(&dir, false);
    app.toolkit.prefs_path = Some(dir.join("tool_prefs.json"));
    app.open_path(&file);
    let id = app.editor.active().unwrap().id;
    let store = FileHistoryStore::new(dir.join("file-history"));
    assert!(store.list_snapshots(&file).is_empty());

    // 第一次覆盖保存：快照旧磁盘内容 v1。
    app.run(Command::SelectAll);
    app.run(Command::Insert("v2\n".into()));
    assert!(app.save_document(id, None));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2\n");
    let first = store.list_snapshots(&file);
    assert_eq!(first.len(), 1);
    assert_eq!(store.read_snapshot(&file, &first[0].id).unwrap(), b"v1\n");

    // 第二次覆盖保存：新增 v2 快照（留出时间差确保快照 id 不同）。
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.run(Command::SelectAll);
    app.run(Command::Insert("v3\n".into()));
    assert!(app.save_document(id, None));
    let versions = store.list_snapshots(&file);
    assert_eq!(versions.len(), 2);
    assert_eq!(
        store.read_snapshot(&file, &versions[0].id).unwrap(),
        b"v2\n"
    );

    // 标签右键菜单包含本地历史版本入口。
    paint(&mut app);
    app.open_context_menu(MenuTarget::Tab(id), (0.0, 0.0));
    let entries = &app.overlays.context_menu.as_ref().unwrap().entries;
    assert!(
        entries
            .iter()
            .any(|entry| matches!(entry, MenuEntry::Item(MenuCommand::LocalHistory, true)))
    );

    // 打开历史版本对话框并恢复最新快照到新标签。
    app.open_local_history(id);
    paint(&mut app);
    assert!(app.overlays.local_history.is_some());
    assert_eq!(
        app.overlays.local_history.as_ref().unwrap().snapshots.len(),
        2
    );
    // 键盘 Home/End 跳首末版本，方向键循环移动。
    use winit::keyboard::{Key, NamedKey};
    app.local_history_key(&Key::Named(NamedKey::End));
    assert_eq!(app.overlays.local_history.as_ref().unwrap().selected, 1);
    app.local_history_key(&Key::Named(NamedKey::ArrowDown));
    assert_eq!(app.overlays.local_history.as_ref().unwrap().selected, 0);
    app.local_history_key(&Key::Named(NamedKey::ArrowUp));
    assert_eq!(app.overlays.local_history.as_ref().unwrap().selected, 1);
    app.local_history_key(&Key::Named(NamedKey::Home));
    assert_eq!(app.overlays.local_history.as_ref().unwrap().selected, 0);
    paint(&mut app);
    click_layout(&mut app, |layout| layout.restore);
    paint(&mut app);
    assert!(app.overlays.local_history.is_none());
    let restored = app.editor.active().expect("恢复标签");
    assert_eq!(
        restored.text_range(0, restored.text().end_pos()).unwrap(),
        "v2\n"
    );
    assert_ne!(restored.id, id, "恢复内容应打开新标签，不动原文件");

    // 再次打开并清空：第一次点击确认，第二次清空。
    app.open_local_history(id);
    paint(&mut app);
    click_layout(&mut app, |layout| layout.clear);
    assert!(
        app.overlays
            .local_history
            .as_ref()
            .is_some_and(|dialog| dialog.clear_armed)
    );
    click_layout(&mut app, |layout| layout.clear);
    assert!(
        app.overlays
            .local_history
            .as_ref()
            .is_some_and(|dialog| dialog.snapshots.is_empty())
    );
    assert!(store.list_snapshots(&file).is_empty());
    // Esc 关闭对话框。
    app.local_history_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Escape,
    ));
    assert!(app.overlays.local_history.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
