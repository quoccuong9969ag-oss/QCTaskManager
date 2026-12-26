//! Năm mục của tab Tăng tốc (mục B8b của PLAN.md): đọc trạng thái, bật và hoàn tác.
//!
//! Giá trị cũ được ghi lại trước khi đổi. Hoàn tác trả đúng giá trị đó, kể cả khi trước đó không có.

mod backup;
mod place;
mod system;

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::act::run;
use crate::model::tweak::{self as model, Day, Value};
use crate::replace;
use crate::win::elevation;
use crate::win::registry::{self, Hive};
use backup::Undo;
use place::Place;

/// Tham số cho bản chạy với quyền quản trị. Chỉ nhận các tên trong `ENABLES` và `UNDOS`.
pub const COMMAND: &str = "--tang-toc";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Power,
    Effects,
    GameBar,
    Update,
    MemoryIntegrity,
}

pub const ITEMS: [Item; 5] = [
    Item::Power,
    Item::Effects,
    Item::GameBar,
    Item::Update,
    Item::MemoryIntegrity,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Máy không có phần này.
    Missing,
    Unreadable,
    /// Chính sách khác đang quản lý.
    Managed,
    /// Windows đã ở sẵn mức này, không phải do app.
    Already,
    Off,
    On,
    /// Đang tạm dừng cập nhật tới ngày này.
    Until(Day),
    /// Đã hết hạn tạm dừng.
    Expired(Day),
    /// App đã đổi, rồi nơi khác đổi tiếp.
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Người dùng bấm Không ở câu hỏi quyền quản trị.
    Cancelled,
    /// Trạng thái hiện tại không cho đổi.
    NotAllowed,
    /// Không đổi được; đã để lại như cũ.
    NotSaved,
    /// Nơi khác đã đổi sau khi app bật, nên chưa trả lại.
    Changed,
    /// Không trả lại được giá trị cũ. Phần ghi nhớ vẫn còn.
    NotUndone,
    Unknown,
}

const FIRST_CODE: u8 = 10;
const FAILURES: [Failure; 5] = [
    Failure::NotAllowed,
    Failure::NotSaved,
    Failure::Changed,
    Failure::NotUndone,
    Failure::Unknown,
];

impl Failure {
    pub fn text(self) -> &'static str {
        match self {
            Self::Cancelled => "",
            Self::NotAllowed => "Trạng thái của mục này vừa thay đổi, nên app chưa đổi gì.",
            Self::NotSaved => "Windows không nhận thay đổi này, nên app đã để lại như cũ.",
            Self::Changed => "Có mục đã bị nơi khác đổi sau khi bạn bật, nên app để nguyên mục đó.",
            Self::NotUndone => {
                "Không trả lại được giá trị cũ. App vẫn nhớ giá trị đó, bạn có thể thử lại."
            }
            Self::Unknown => "Không làm xong được. Hãy thử lại.",
        }
    }
}

/// Số ngày chỉ dùng cho mục tạm dừng cập nhật.
const ENABLES: [(&str, Item, Day); 4] = [
    ("game", Item::GameBar, 0),
    ("cap-nhat-7", Item::Update, 7),
    ("cap-nhat-35", Item::Update, 35),
    ("nhan", Item::MemoryIntegrity, 0),
];
const UNDOS: [(&str, Item); 3] = [
    ("game", Item::GameBar),
    ("cap-nhat", Item::Update),
    ("nhan", Item::MemoryIntegrity),
];

impl Item {
    fn places(self) -> &'static [Place] {
        match self {
            Self::Power => &[Place::Power],
            Self::Effects => &[
                Place::ClientAnimation,
                Place::WindowAnimation,
                Place::Transparency,
            ],
            Self::GameBar => &[Place::GameBar],
            Self::Update => &[Place::PauseUpdate],
            Self::MemoryIntegrity => &[Place::MemoryIntegrity],
        }
    }

    pub fn is_machine(self) -> bool {
        self.places().iter().any(|place| place.is_machine())
    }

    /// Làm máy kém an toàn hơn khi bật.
    pub fn is_risky(self) -> bool {
        matches!(self, Self::Update | Self::MemoryIntegrity)
    }

    fn target(self, days: Day) -> Value {
        match self {
            Self::Power => Value::Text(system::HIGH_PERFORMANCE.to_owned()),
            Self::Update => Value::Text(model::pause_start(today(), days)),
            _ => Value::Number(0),
        }
    }

    pub fn state(self) -> State {
        let mut is_ours = false;
        for place in self.places() {
            match backup::undo(*place) {
                Err(_) => return State::Unreadable,
                Ok(Undo::Changed(_)) => return State::Changed,
                Ok(Undo::Ready(_)) => is_ours = true,
                Ok(Undo::Nothing) => {}
            }
        }
        if is_ours {
            return match (self, Place::PauseUpdate.read()) {
                (Self::Update, Ok(Some(Value::Text(start)))) => match model::pause_end(&start) {
                    Some(end) if end > today() => State::Until(end),
                    Some(end) => State::Expired(end),
                    None => State::Unreadable,
                },
                (Self::Update, _) => State::Unreadable,
                _ => State::On,
            };
        }
        self.untouched()
    }

    /// Trạng thái khi app chưa đổi gì ở mục này.
    fn untouched(self) -> State {
        match self {
            Self::Power => match system::has_high_performance() {
                false => State::Missing,
                true => self.compare(),
            },
            Self::Effects => self.compare(),
            Self::GameBar => match system::has_game_bar() {
                None => State::Unreadable,
                Some(false) => State::Missing,
                Some(true) => self.managed(),
            },
            Self::Update => self.managed(),
            Self::MemoryIntegrity => match system::is_memory_integrity_on() {
                None => State::Unreadable,
                Some(false) => State::Already,
                Some(true) if is_integrity_locked() => State::Managed,
                Some(true) => self.compare(),
            },
        }
    }

    fn compare(self) -> State {
        let target = Some(self.target(0));
        let mut is_same = true;
        for place in self.places() {
            match place.read() {
                Ok(value) => is_same &= value == target,
                Err(_) => return State::Unreadable,
            }
        }
        if is_same { State::Already } else { State::Off }
    }

    /// Chỗ dành cho chính sách: đã có giá trị thì là của người khác đặt.
    fn managed(self) -> State {
        for place in self.places() {
            match place.read() {
                Ok(None) => {}
                Ok(Some(_)) => return State::Managed,
                Err(_) => return State::Unreadable,
            }
        }
        State::Off
    }
}

/// Bị khoá trong phần mềm khởi động của máy, hoặc do chính sách đặt. Đọc không được cũng coi là khoá.
fn is_integrity_locked() -> bool {
    let read = |path, name| registry::lookup(Hive::LocalMachine, path, name);
    let locked = Place::MemoryIntegrity
        .registry()
        .map(|(_, path, _)| read(path, "Locked"));
    // <https://learn.microsoft.com/windows/client-management/mdm/policy-csp-virtualizationbasedtechnology>
    let policy = read(
        r"SOFTWARE\Policies\Microsoft\Windows\DeviceGuard",
        "HypervisorEnforcedCodeIntegrity",
    );
    !matches!(locked, Some(Ok(None | Some(Value::Number(0))))) || policy != Ok(None)
}

/// Bảo vệ nhân đã được đổi nhưng Windows còn chạy theo mức cũ.
pub fn needs_restart() -> bool {
    Item::MemoryIntegrity.state() == State::On && system::is_memory_integrity_on() == Some(true)
}

pub fn today() -> Day {
    // SAFETY: hàm không nhận tham số và luôn thành công.
    let now = unsafe { GetLocalTime() };
    model::day_of(now.wYear.into(), now.wMonth.into(), now.wDay.into())
}

/// Bật một mục, hỏi quyền quản trị nếu cần. Có thể lâu nên không gọi trên luồng giao diện.
pub fn enable(item: Item, days: Day) -> Result<(), Failure> {
    if !item.is_machine() || elevation::is_elevated().unwrap_or(false) {
        return enable_here(item, days);
    }
    let name = ENABLES
        .iter()
        .find(|(_, known, known_days)| (*known, *known_days) == (item, days))
        .map(|(name, ..)| *name)
        .ok_or(Failure::Unknown)?;
    as_admin(&format!("bat {name}"))
}

fn enable_here(item: Item, days: Day) -> Result<(), Failure> {
    if !matches!(item.state(), State::Off | State::Expired(_)) {
        return Err(Failure::NotAllowed);
    }
    backup::apply(item.places(), &item.target(days))
}

/// Hoàn tác nhiều mục, chỉ hỏi quyền quản trị một lần. `is_forced`: trả giá trị cũ kể cả khi nơi khác
/// đã đổi.
pub fn undo(items: &[Item], is_forced: bool) -> Result<(), Failure> {
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    let (machine, own): (Vec<Item>, Vec<Item>) = items
        .iter()
        .partition(|item| item.is_machine() && !is_elevated);
    let mut result = undo_here(&own, is_forced);
    let names: Vec<&str> = UNDOS
        .iter()
        .filter(|(_, item)| machine.contains(item))
        .map(|(name, _)| *name)
        .collect();
    if !names.is_empty() {
        let verb = if is_forced { "tra-lai" } else { "tat" };
        result = as_admin(&format!("{verb} {}", names.join(" "))).and(result);
    }
    result
}

fn undo_here(items: &[Item], is_forced: bool) -> Result<(), Failure> {
    let mut result = Ok(());
    for place in items.iter().flat_map(|item| item.places()) {
        result = result.and(backup::revert(*place, is_forced));
    }
    result
}

/// Các mục app đang giữ giá trị cũ.
pub fn active() -> Vec<Item> {
    let is_active = |item: &Item| {
        matches!(
            item.state(),
            State::On | State::Until(_) | State::Expired(_) | State::Changed
        )
    };
    ITEMS.into_iter().filter(is_active).collect()
}

/// Trước khi gỡ app: hoàn tác các mục của máy. Mục nơi khác đã đổi thì để nguyên và thôi ghi nhớ.
pub fn undo_machine() -> Result<(), Failure> {
    clean(true)
}

/// Như trên, cho các mục của riêng người dùng này.
pub fn undo_user() -> Result<(), Failure> {
    clean(false)
}

fn clean(is_machine: bool) -> Result<(), Failure> {
    for item in ITEMS.iter().filter(|item| item.is_machine() == is_machine) {
        for place in item.places() {
            match backup::revert(*place, false) {
                Err(Failure::Changed) => backup::forget(*place),
                result => result?,
            }
        }
    }
    Ok(())
}

fn as_admin(command: &str) -> Result<(), Failure> {
    let own = replace::own_exe().ok_or(Failure::Unknown)?;
    match run::wait_as_admin(&own.to_string_lossy(), &format!("{COMMAND} {command}")) {
        Ok(0) => Ok(()),
        Ok(code) => Err(from_code(code)),
        Err(run::Failure::Cancelled) => Err(Failure::Cancelled),
        Err(run::Failure::Other(_)) => Err(Failure::Unknown),
    }
}

/// Phần chạy với quyền quản trị. Có một tên lạ thì không làm gì. Trả về mã thoát.
pub fn run_command(arguments: &[String]) -> u8 {
    let result = match arguments.split_first() {
        Some((verb, names)) => perform(verb, names),
        None => Err(Failure::Unknown),
    };
    result.map_or_else(code, |()| 0)
}

fn perform(verb: &str, names: &[String]) -> Result<(), Failure> {
    if verb == "bat" {
        let [name] = names else {
            return Err(Failure::Unknown);
        };
        let found = ENABLES.iter().find(|(known, ..)| known == name);
        let (_, item, days) = found.ok_or(Failure::Unknown)?;
        return enable_here(*item, *days);
    }
    let is_forced = match verb {
        "tat" => false,
        "tra-lai" => true,
        _ => return Err(Failure::Unknown),
    };
    let find = |name: &String| UNDOS.iter().find(|(known, _)| known == name);
    let items: Option<Vec<Item>> = names
        .iter()
        .map(|name| find(name).map(|(_, item)| *item))
        .collect();
    undo_here(&items.ok_or(Failure::Unknown)?, is_forced)
}

fn code(failure: Failure) -> u8 {
    let at = FAILURES.iter().position(|known| *known == failure);
    FIRST_CODE + at.unwrap_or(FAILURES.len() - 1) as u8
}

fn from_code(code: u32) -> Failure {
    let at = code.checked_sub(FIRST_CODE.into());
    at.and_then(|at| FAILURES.get(at as usize))
        .copied()
        .unwrap_or(Failure::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_la_thi_khong_lam() {
        for command in [
            "",
            "bat",
            "bat la",
            "bat cap-nhat",
            "bat game nhan",
            "tat game la",
            "la game",
        ] {
            let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
            assert_eq!(run_command(&words), code(Failure::Unknown), "{command}");
        }
    }

    #[test]
    fn ma_thoat_doi_duoc_hai_chieu() {
        for failure in FAILURES {
            assert_eq!(from_code(code(failure).into()), failure);
        }
        assert_eq!(from_code(1), Failure::Unknown);
    }

    #[test]
    fn doc_duoc_trang_thai() {
        for item in ITEMS {
            let state = item.state();
            println!("{item:?}: {state:?}");
            assert_ne!(state, State::Unreadable, "{item:?}");
        }
    }
}
