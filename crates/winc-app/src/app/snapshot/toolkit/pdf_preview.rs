//! Base64 文件解码的 PDF 预览测试。

use super::*;

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn minimal_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << >> >>",
        "<< /Length 0 >>\nstream\n\nendstream",
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn base64_pdf_decode_renders_first_page_preview() {
    let pdf = minimal_pdf();
    let encoded = winc_toolkit::base64::encode_bytes(&pdf, false, false, "application/pdf");
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::File),
    );
    paint(&mut app);
    assert!(app.base64_is_file_decode());
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(encoded));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_none());
    let binary = app.toolkit.binary.as_ref().expect("PDF 二进制结果");
    assert_eq!(binary.mime, "application/pdf");
    assert!(
        app.toolkit.base64_image.is_some(),
        "PDF 第一页应渲染为预览位图"
    );
}
