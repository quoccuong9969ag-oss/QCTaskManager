//! Tab Tăng tốc: năm cài đặt của Windows, mỗi mục có trạng thái, được gì, mất gì, nút bật và hoàn tác.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result as WindowsResult, w};

use super::actions::{self, Done};
use super::page::{self, BUTTON_HEIGHT, Fonts, GAP, Layout, PADDING};
use super::{Controls, dialogs, processes, slow};
use crate::model::tweak::show;
use crate::tweak::{self, Failure, ITEMS, Item, State};

const CLASS: PCWSTR = w!("QCTaskManagerBoost");
/// Kích thước ở 96 DPI.
const BUTTON_WIDTH: i32 = 130;

/// Mỗi mục có ba nút liền nhau, bắt đầu từ mã này.
const ID_BUTTON: usize = 1;
const BUTTONS: usize = 3;
const ENABLE: usize = 0;
/// Chỉ mục tạm dừng cập nhật có nút này.
const LONGER: usize = 1;
const UNDO: usize = 2;
const ID_UNDO_ALL: usize = 100;

const SHORT_PAUSE: i64 = 7;
const LONG_PAUSE: i64 = 35;

/// Việc vừa làm, để báo kết quả.
#[derive(Clone, Debug)]
pub enum Work {
    Enable(Item),
    Undo(Vec<Item>),
}

#[derive(Clone, Copy)]
struct Block {
    title: HWND,
    text: HWND,
    buttons: [HWND; BUTTONS],
}

struct Pane {
    window: HWND,
    dpi: i32,
    fonts: Fonts,
    intro: HWND,
    blocks: [Block; ITEMS.len()],
    /// Tiêu đề của phần giảm bảo mật.
    risky: HWND,
    undo_all: HWND,
    footer: HWND,
    states: [State; ITEMS.len()],
    needs_restart: bool,
    scrolled: i32,
}

thread_local! {
    /// Không gửi thông điệp Windows trong lúc đang mượn.
    static PANE: RefCell<Option<Pane>> = const { RefCell::new(None) };
}

fn with<R>(action: impl FnOnce(&mut Pane) -> R) -> Option<R> {
    PANE.with(|pane| pane.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn create(parent: HWND, id: usize, dpi: i32) -> WindowsResult<HWND> {
    let window = page::create(parent, CLASS, w!("Tăng tốc"), id, Some(pane_proc))?;
    let block = |index: usize| {
        let id = ID_BUTTON + index * BUTTONS;
        let first = match ITEMS[index] {
            Item::Update => w!("Tạm dừng 7 ngày"),
            _ => w!("Bật"),
        };
        Ok::<_, windows::core::Error>(Block {
            title: page::label(window)?,
            text: page::label(window)?,
            buttons: [
                page::button(window, first, id + ENABLE)?,
                page::button(window, w!("Tạm dừng 35 ngày"), id + LONGER)?,
                page::button(window, w!("Hoàn tác"), id + UNDO)?,
            ],
        })
    };
    let pane = Pane {
        window,
        dpi,
        fonts: Fonts::new(dpi),
        intro: page::label(window)?,
        blocks: [block(0)?, block(1)?, block(2)?, block(3)?, block(4)?],
        risky: page::label(window)?,
        undo_all: page::button(window, w!("Hoàn tác tất cả"), ID_UNDO_ALL)?,
        footer: page::label(window)?,
        states: [State::Unreadable; ITEMS.len()],
        needs_restart: false,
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
    let Some((old, normal, big, (titles, others))) = with(|pane| {
        pane.dpi = dpi;
        let old = std::mem::replace(&mut pane.fonts, Fonts::new(dpi));
        (old, pane.fonts.normal, pane.fonts.big, controls(pane))
    }) else {
        return;
    };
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
    let mut others = vec![pane.intro, pane.undo_all, pane.footer];
    for block in &pane.blocks {
        others.push(block.text);
        others.extend(block.buttons);
    }
    (titles.chain([pane.risky]).collect(), others)
}

/// Đọc lại trạng thái từ Windows.
pub fn refresh() {
    if with(|_| ()).is_none() {
        return;
    }
    let states = ITEMS.map(Item::state);
    let needs_restart = tweak::needs_restart();
    with(|pane| {
        pane.states = states;
        pane.needs_restart = needs_restart;
    });
    arrange();
}

fn title(item: Item) -> &'static str {
    match item {
        Item::Power => "Nguồn hiệu năng cao",
        Item::Effects => "Giảm hiệu ứng hình ảnh",
        Item::GameBar => "Tắt ghi hình game",
        Item::Update => "Tạm dừng Windows Update",
        Item::MemoryIntegrity => "Tắt bảo vệ nhân (Memory integrity)",
    }
}

fn gain_and_loss(item: Item) -> &'static str {
    match item {
        Item::Power => {
            "Được: CPU ít hạ tốc độ hơn khi rảnh.\nMất: máy nóng hơn và tốn điện, tốn pin hơn."
        }
        Item::Effects => {
            "Được: bớt chuyển động và độ trong suốt, đỡ việc cho card đồ họa.\nMất: cửa sổ hiện ra và \
             thu nhỏ không còn chuyển động."
        }
        Item::GameBar => {
            "Được: Windows không ghi hình ngầm khi chơi game.\nMất: không dùng được mọi kiểu ghi hình của \
             Game Bar (Win+G)."
        }
        Item::Update => {
            "Được: Windows không tải và cài bản cập nhật hằng tháng trong lúc bạn cần máy.\nMất: máy \
             không có bản vá bảo mật trong thời gian đó. Hết hạn thì Windows tự cập nhật lại, app không \
             tự gia hạn."
        }
        Item::MemoryIntegrity => {
            "Được: nhẹ hơn cho CPU đời cũ.\nMất: phần mềm độc hại dễ chen vào phần lõi của Windows hơn. \
             Phải khởi động lại máy mới có hiệu lực."
        }
    }
}

fn status(item: Item, state: State, needs_restart: bool) -> String {
    match (item, state) {
        (_, State::Missing) => "Máy này không có.".to_owned(),
        (_, State::Unreadable) => "Không đọc được.".to_owned(),
        (_, State::Managed) => "Đang do chính sách khác quản lý, nên app không đổi.".to_owned(),
        (Item::Power, State::Already) => "Đang dùng sẵn.".to_owned(),
        (_, State::Already) => "Đang tắt sẵn.".to_owned(),
        (_, State::Off) => "Chưa bật.".to_owned(),
        (Item::MemoryIntegrity, State::On) if needs_restart => {
            "Đã bật, chờ bạn khởi động lại máy.".to_owned()
        }
        (_, State::On) => "Đang bật.".to_owned(),
        (_, State::Until(day)) => format!("Đang tạm dừng tới ngày {}.", show(day)),
        (_, State::Expired(day)) => format!("Đã hết hạn tạm dừng từ ngày {}.", show(day)),
        (_, State::Changed) => "Đã bị nơi khác đổi sau khi bạn bật.".to_owned(),
    }
}

/// Nút nào hiện, và có bấm được không.
fn buttons(item: Item, state: State) -> [Option<bool>; BUTTONS] {
    let can_enable = matches!(state, State::Off | State::Expired(_));
    let can_undo = is_active(state);
    let is_fixed = matches!(state, State::Missing | State::Unreadable | State::Managed);
    if is_fixed || state == State::Already {
        return [None; BUTTONS];
    }
    [
        Some(can_enable),
        (item == Item::Update).then_some(can_enable),
        Some(can_undo),
    ]
}

fn is_active(state: State) -> bool {
    matches!(
        state,
        State::On | State::Until(_) | State::Expired(_) | State::Changed
    )
}

const INTRO: &str = "Mỗi mục đổi một cài đặt có sẵn của Windows. App nhớ cài đặt cũ, và nút Hoàn tác trả lại \
                     đúng như trước.";
const FOOTER: &str =
    "Các mục này chưa được đo trên máy của bạn, nên chưa biết giúp nhanh hơn bao nhiêu.";

fn arrange() {
    arrange_at(|now| now);
}

/// Sắp lại trang và cuộn tới chỗ mới tính từ chỗ đang cuộn.
fn arrange_at(place: impl Fn(i32) -> i32) {
    let Some((window, dpi, normal, big, shown, states, needs_restart, scrolled, all)) =
        with(|pane| {
            (
                pane.window,
                pane.dpi,
                pane.fonts.normal,
                pane.fonts.big,
                (
                    pane.intro,
                    pane.blocks,
                    pane.risky,
                    pane.undo_all,
                    pane.footer,
                ),
                pane.states,
                pane.needs_restart,
                (pane.scrolled, place(pane.scrolled)),
                controls(pane),
            )
        })
    else {
        return;
    };
    let Some(mut layout) = Layout::new(window, dpi) else {
        return;
    };
    let (intro, blocks, risky, undo_all, footer) = shown;
    let width = layout.width();
    let left = width - layout.size(BUTTON_WIDTH + PADDING);
    let mut enabled = vec![(undo_all, states.into_iter().any(is_active))];
    layout.text(intro, INTRO.to_owned(), normal, width);
    layout.space(PADDING);
    for ((item, block), state) in ITEMS.into_iter().zip(blocks).zip(states) {
        if item == Item::Update {
            layout.text(risky, "Giảm bảo mật".to_owned(), big, width);
            layout.space(PADDING);
        }
        // Không có gói nguồn này thì không có gì để nói.
        if (item, state) == (Item::Power, State::Missing) {
            continue;
        }
        let mut button_top = layout.top;
        layout.text(block.title, title(item).to_owned(), big, left);
        layout.space(GAP);
        let text = format!(
            "{}\n{}",
            status(item, state, needs_restart),
            gain_and_loss(item)
        );
        layout.text(block.text, text, normal, left);
        for (button, wanted) in block.buttons.into_iter().zip(buttons(item, state)) {
            if let Some(is_enabled) = wanted {
                layout.right_button(button, button_top, BUTTON_WIDTH);
                button_top += layout.size(BUTTON_HEIGHT + GAP);
                enabled.push((button, is_enabled));
            }
        }
        layout.top = layout.top.max(button_top);
        layout.space(PADDING);
    }
    layout.left_button(undo_all, BUTTON_WIDTH);
    layout.space(PADDING);
    layout.text(footer, FOOTER.to_owned(), normal, width);
    let before = scrolled.0;
    let scrolled = layout.clamp(scrolled.1);
    with(|pane| pane.scrolled = scrolled);
    layout.apply(all.0.into_iter().chain(all.1), before, scrolled);
    for (button, is_enabled) in enabled {
        // SAFETY: các nút còn sống.
        let _ = unsafe { EnableWindow(button, is_enabled) };
    }
}

fn press(controls: Controls, item: Item, button: usize) {
    let days = match (item, button) {
        (_, UNDO) => return undo(controls, vec![item]),
        (Item::Update, LONGER) => LONG_PAUSE,
        (Item::Update, _) => SHORT_PAUSE,
        _ => 0,
    };
    if !item.is_risky() || ask_enable(controls.window, item, days) {
        actions::start(controls, "Đang đợi Windows...", move || {
            Done::Tweak(Work::Enable(item), tweak::enable(item, days))
        });
    }
}

fn ask_enable(window: HWND, item: Item, days: i64) -> bool {
    let (heading, text, action) = match item {
        Item::Update => (
            format!(
                "Tạm dừng Windows Update tới ngày {}?",
                show(tweak::today() + days)
            ),
            "Trong thời gian này máy không nhận bản vá bảo mật hằng tháng. Hết hạn thì Windows tự cập \
             nhật lại.\n\nChưa chắc mẫu virus mới còn tự về trong lúc tạm dừng, nhưng bạn vẫn tự cập nhật được \
             trong Windows Security > Virus & threat protection.",
            "Tạm dừng",
        ),
        _ => (
            "Tắt bảo vệ nhân của Windows?".to_owned(),
            "Phần mềm độc hại sẽ dễ chen vào phần lõi của Windows hơn. Chỉ nên tắt khi máy thật sự chậm \
             và bạn đã đo thấy có khác.\n\nThay đổi có hiệu lực sau khi bạn tự khởi động lại máy.",
            "Tắt bảo vệ",
        ),
    };
    dialogs::ask(window, &heading, text, action, "Hủy", true)
}

fn undo(controls: Controls, items: Vec<Item>) {
    let is_changed = items.iter().any(|item| item.state() == State::Changed);
    // Hoàn tác nhiều mục thì mục bị nơi khác đổi được để nguyên, muốn trả lại phải bấm riêng.
    let is_forced = is_changed
        && items.len() == 1
        && dialogs::ask(
            controls.window,
            "Cài đặt này đã bị nơi khác đổi",
            "Sau khi bạn bật mục này, bạn hoặc một app khác đã đổi tiếp. Vẫn trả về như trước khi bật?",
            "Vẫn trả về",
            "Để nguyên",
            true,
        );
    if is_changed && items.len() == 1 && !is_forced {
        return;
    }
    actions::start(controls, "Đang đợi Windows...", move || {
        let result = tweak::undo(&items, is_forced);
        Done::Tweak(Work::Undo(items), result)
    });
}

/// Dòng nhắc ở tab Vì sao chậm khi có mục giảm bảo mật đang bật.
pub fn risk() -> Option<String> {
    let names: Vec<&str> = risky_active().into_iter().map(title).collect();
    let is_any = !names.is_empty();
    is_any.then(|| {
        format!(
            "(i) Bạn đang bật mục giảm bảo mật ở tab Tăng tốc: {}.",
            names.join(", ")
        )
    })
}

fn risky_active() -> Vec<Item> {
    let mut items = tweak::active();
    items.retain(|item| item.is_risky());
    items
}

pub fn undo_risky() {
    if let Some(controls) = processes::controls() {
        undo(controls, risky_active());
    }
}

pub fn finish(controls: Controls, work: Work, result: Result<(), Failure>) {
    let is_kernel = |item: &Item| *item == Item::MemoryIntegrity;
    let note = match (&result, &work) {
        (Ok(()), Work::Enable(item)) if is_kernel(item) => {
            Some("Đã đổi. Khởi động lại máy để có hiệu lực.")
        }
        (Ok(()), Work::Undo(items)) if items.iter().any(is_kernel) => {
            Some("Đã hoàn tác. Khởi động lại máy để bảo vệ nhân chạy lại.")
        }
        (Ok(()), Work::Enable(_)) => Some("Đã bật. Bấm Hoàn tác để trả lại như trước."),
        (Ok(()), Work::Undo(_)) => Some("Đã trả lại như trước khi bật."),
        (Err(_), _) => None,
    };
    processes::set_note(note.map(str::to_owned));
    refresh();
    slow::refresh_risk();
    if let Err(failure) = result
        && failure != Failure::Cancelled
    {
        dialogs::error(controls.window, failure.text());
    }
}

extern "system" fn pane_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_COMMAND {
        let id = wparam.0 & 0xFFFF;
        if wparam.0 >> 16 == BN_CLICKED as usize
            && let Some(controls) = processes::controls()
        {
            let index = id.wrapping_sub(ID_BUTTON);
            if id == ID_UNDO_ALL {
                undo(controls, tweak::active());
            } else if let Some(item) = ITEMS.get(index / BUTTONS) {
                press(controls, *item, index % BUTTONS);
            }
        }
        return LRESULT(0);
    }
    let dpi = with(|pane| pane.dpi).unwrap_or(super::BASE_DPI);
    page::handle(window, message, wparam, lparam, dpi, |place| {
        arrange_at(place);
    })
}
