//! 从窗口外打开文件时的工具分流测试（`.md` / `.pdf` / Office）。

use super::*;

#[test]
fn external_markdown_pdf_and_office_files_open_in_tools() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();

    let md = dir.path().join("note.md");
    std::fs::write(&md, "# Hello\n\nbody").expect("写 Markdown");
    app.open_from_outside(&md);
    assert_eq!(app.toolkit_page(), Some(ToolId::Generic("markdown_editor")));
    assert!(
        app.markdown_active_doc()
            .is_some_and(|doc| doc.path.as_deref() == Some(md.to_string_lossy().as_ref())),
        "Markdown 文件应作为工具文档打开"
    );

    let pdf = dir.path().join("doc.pdf");
    std::fs::write(&pdf, b"%PDF-1.4\n").expect("写 PDF");
    app.open_from_outside(&pdf);
    assert_eq!(app.toolkit_page(), Some(ToolId::Generic("pdf_editor")));
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        pdf.to_string_lossy().as_ref()
    );
    assert!(
        app.toolkit
            .simple_file_tabs
            .get("pdf_editor")
            .is_some_and(|tabs| tabs
                .tabs
                .iter()
                .any(|tab| tab.path == pdf.to_string_lossy())),
        "PDF 文件应进入多文档标签"
    );

    let docx = dir.path().join("doc.docx");
    let bytes = winc_preview::docx::write_docx_from_markdown("Hello office").expect("写 docx");
    std::fs::write(&docx, bytes).expect("保存 docx");
    app.open_from_outside(&docx);
    assert_eq!(app.toolkit_page(), Some(ToolId::Generic("office_editor")));
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        docx.to_string_lossy().as_ref()
    );
    let output = app
        .toolkit
        .generic
        .output
        .map(|id| text(&app, id))
        .unwrap_or_default();
    assert!(output.contains("Hello office"), "output: {output}");
}

#[test]
fn markdown_dropped_in_editor_stays_in_editor_while_pdf_routes_to_tool() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();

    let md = dir.path().join("drop.md");
    std::fs::write(&md, "# Editor").expect("写 Markdown");
    app.open_from_outside_with(&md, false);
    assert_ne!(
        app.toolkit_page(),
        Some(ToolId::Generic("markdown_editor")),
        "拖入编辑区的 Markdown 保持编辑器打开"
    );
    assert!(
        app.editor.active().and_then(|doc| doc.path.clone()) == Some(md.clone()),
        "Markdown 应在编辑器中打开"
    );

    let pdf = dir.path().join("drop.pdf");
    std::fs::write(&pdf, b"%PDF-1.4\n").expect("写 PDF");
    app.open_from_outside_with(&pdf, false);
    assert_eq!(
        app.toolkit_page(),
        Some(ToolId::Generic("pdf_editor")),
        "PDF 即使拖入编辑区也走 PDF 工具"
    );
}
