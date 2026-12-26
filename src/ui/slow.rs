//! Tab Vì sao chậm: mỗi kết luận là một khối chữ kèm nút mở app đó ở tab Tiến trình.

use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use super::page::{self, Fonts, GAP, Layout, PADDING};
use super::{boost, processes};
use crate::model::diagnose::{Finding, Report};
use crate::model::performance::uptime;

const CLASS: PCWSTR = w!("QCTaskManagerSlow");
/// Bằng số kết luận tối đa của phần chẩn đoán.
const BLOCKS: usize = 4;
const ID_BUTTON: usize = 1;
const ID_UNDO: usize = ID_BUTTON + BLOCKS;

/// Kích thước ở 96 DPI.
const BUTTON_WIDTH: i32 = 120;

#[derive(Clone, Copy)]
struct Block {
    title: HWND,
    text: HWND,
    button: HWND,
}

struct Pane {
    window: HWND,
    dpi: i32,
    fonts: Fonts,
    heading: HWND,
    blocks: [Block; BLOCKS],
    /// Nhắc các mục giảm bảo mật đang bật ở tab Tăng tốc, và nút hoàn tác chúng.
    risk: HWND,
    undo: HWND,
    footer: HWND,
    report: Option<Report>,
    risk_text: Option<String>,
    scrolled: i32,
}

thread_local! {
    /// Không gửi thông điệp Windows trong lúc đang mượn.
    static PANE: RefCell<Option<Pane>> = const { RefCell::new(None) };
}

fn with<R>(action: impl FnOnce(&mut Pane) -> R) -> Option<R> {
    PANE.with(|pane| pane.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn create(parent: HWND, id: usize, dpi: i32) -> Result<HWND> {
    let window = page::create(parent, CLASS, w!("Vì sao chậm"), id, Some(pane_proc))?;
    let block = |index: usize| {
        Ok::<_, windows::core::Error>(Block {
            title: page::label(window)?,
            text: page::label(window)?,
            button: page::button(window, w!("Xem tiến trình"), ID_BUTTON + index)?,
        })
    };
    let pane = Pane {
        window,
        dpi,
        fonts: Fonts::new(dpi),
        heading: page::label(window)?,
        blocks: [block(0)?, block(1)?, block(2)?, block(3)?],
        risk: page::label(window)?,
        undo: page::button(window, w!("Hoàn tác"), ID_UNDO)?,
        footer: page::label(window)?,
        report: None,
        risk_text: None,
        scrolled: 0,
    };
    PANE.set(Some(pane));
    apply_dpi(dpi);
    Ok(window)
}

pub fn stop() {
    drop(PANE.take());
}

/// Tab chưa được mở lần nào thì không làm gì.
pub fn apply_dpi(dpi: i32) {
    let Some((old, normal, big, controls)) = with(|pane| {
        pane.dpi = dpi;
        let old = std::mem::replace(&mut pane.fonts, Fonts::new(dpi));
        (old, pane.fonts.normal, pane.fonts.big, controls(pane))
    }) else {
        return;
    };
    let (titles, others) = controls;
    for control in titles {
        page::set_font(control, big);
    }
    for control in others {
        page::set_font(control, normal);
    }
    drop(old);
    arrange();
}

/// Các ô chữ to, rồi các ô còn lại.
fn controls(pane: &Pane) -> (Vec<HWND>, Vec<HWND>) {
    let titles = pane.blocks.iter().map(|block| block.title);
    let others = pane
        .blocks
        .iter()
        .flat_map(|block| [block.text, block.button]);
    (
        titles.chain([pane.heading]).collect(),
        others.chain([pane.risk, pane.undo, pane.footer]).collect(),
    )
}

/// Xem lại các mục giảm bảo mật, khi mở tab hoặc khi vừa đổi chúng.
pub fn refresh_risk() {
    if with(|_| ()).is_none() {
        return;
    }
    let text = boost::risk();
    with(|pane| pane.risk_text = text);
    arrange();
}

/// Kết quả chẩn đoán mới. Tab chưa mở thì không làm gì.
pub fn on_report(report: &Report) {
    let is_new = with(|pane| {
        let is_new = pane.report.as_ref() != Some(report);
        if is_new {
            pane.report = Some(report.clone());
        }
        is_new
    });
    if is_new == Some(true) {
        arrange();
    }
}

fn heading(report: Option<&Report>) -> &'static str {
    match report {
        Some(report) if report.is_paused => {
            "Đang tạm dừng làm mới nên không chẩn đoán. Mở Xem, Tốc độ làm mới để chạy lại."
        }
        Some(report) if !report.findings.is_empty() => "Những thứ đang làm chậm máy",
        Some(report) if !report.is_measuring => "Không thấy gì đang làm chậm máy",
        _ => "Đang đo, cần khoảng 10 giây...",
    }
}

fn block_text(finding: &Finding) -> String {
    match finding.culprit.is_empty() {
        true => finding.advice.clone(),
        false => format!("{}\n{}", finding.culprit, finding.advice),
    }
}

fn footer(report: Option<&Report>) -> String {
    let Some(report) = report.filter(|report| !report.is_paused) else {
        return String::new();
    };
    let mut lines: Vec<String> = report
        .reminders
        .iter()
        .map(|reminder| format!("(i) {reminder}"))
        .collect();
    if !report.unread.is_empty() {
        lines.push(format!("Không đọc được: {}.", report.unread.join(", ")));
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    // Không ghi giây, để dòng này không phải vẽ lại ở mỗi nhịp.
    let time = uptime(report.uptime);
    let time = time.rsplit_once(':').map_or(&*time, |(time, _)| time);
    lines.push(format!("Máy đã chạy {time} (giờ:phút)."));
    lines.push(
        "Phần này không xét mạng chậm, máy nóng và card đồ họa, vì chưa đo được chắc chắn."
            .to_owned(),
    );
    lines.join("\n")
}

fn arrange() {
    arrange_at(|now| now);
}

/// Sắp lại trang và cuộn tới chỗ mới tính từ chỗ đang cuộn.
fn arrange_at(place: impl Fn(i32) -> i32) {
    let Some((window, dpi, normal, big, shown, report, risk, scrolled, all)) = with(|pane| {
        (
            pane.window,
            pane.dpi,
            pane.fonts.normal,
            pane.fonts.big,
            (pane.heading, pane.blocks, pane.risk, pane.undo, pane.footer),
            pane.report.clone(),
            pane.risk_text.clone(),
            (pane.scrolled, place(pane.scrolled)),
            controls(pane),
        )
    }) else {
        return;
    };
    let Some(mut layout) = Layout::new(window, dpi) else {
        return;
    };
    let (heading_label, blocks, risk_label, undo, footer_label) = shown;
    let report = report.as_ref();
    let width = layout.width();
    let left = width - layout.size(BUTTON_WIDTH + PADDING);
    layout.text(heading_label, heading(report).to_owned(), big, width);
    layout.space(PADDING);
    let findings = report.map_or(&[][..], |report| &report.findings);
    for (finding, block) in findings.iter().zip(blocks) {
        let start = layout.top;
        layout.text(block.title, format!("(!) {}", finding.title), big, left);
        layout.space(GAP);
        layout.text(block.text, block_text(finding), normal, left);
        if finding.app.is_some() {
            let bottom = layout.right_button(block.button, start, BUTTON_WIDTH);
            layout.top = layout.top.max(bottom);
        }
        layout.space(PADDING);
    }
    if let Some(risk) = risk {
        let bottom = layout.right_button(undo, layout.top, BUTTON_WIDTH);
        layout.text(risk_label, risk, normal, left);
        layout.top = layout.top.max(bottom);
        layout.space(PADDING);
    }
    layout.text(footer_label, footer(report), normal, width);
    let before = scrolled.0;
    let scrolled = layout.clamp(scrolled.1);
    with(|pane| pane.scrolled = scrolled);
    layout.apply(all.0.into_iter().chain(all.1), before, scrolled);
}

extern "system" fn pane_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_COMMAND {
        if wparam.0 >> 16 != BN_CLICKED as usize {
            return LRESULT(0);
        }
        let id = wparam.0 & 0xFFFF;
        if id == ID_UNDO {
            boost::undo_risky();
            return LRESULT(0);
        }
        let index = id.wrapping_sub(ID_BUTTON);
        let app: Option<Arc<str>> =
            with(|pane| pane.report.as_ref()?.findings.get(index)?.app.clone()).flatten();
        if let Some(app) = app {
            processes::reveal(app);
        }
        return LRESULT(0);
    }
    let dpi = with(|pane| pane.dpi).unwrap_or(super::BASE_DPI);
    page::handle(window, message, wparam, lparam, dpi, |place| {
        arrange_at(place);
    })
}
