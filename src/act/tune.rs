//! Mức ưu tiên và nhân CPU của một tiến trình. Mất tác dụng khi tiến trình đó đóng.

use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
    GetProcessAffinityMask, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS, PROCESS_SET_INFORMATION, SetPriorityClass,
    SetProcessAffinityMask,
};

use super::guard::{Checked, Refusal, Target, open_all};

/// Không có mức Thời gian thực, vì nó có thể làm đơ cả máy.
pub const PRIORITIES: [(PROCESS_CREATION_FLAGS, &str); 5] = [
    (HIGH_PRIORITY_CLASS, "Cao"),
    (ABOVE_NORMAL_PRIORITY_CLASS, "Trên bình thường"),
    (NORMAL_PRIORITY_CLASS, "Bình thường"),
    (BELOW_NORMAL_PRIORITY_CLASS, "Dưới bình thường"),
    (IDLE_PRIORITY_CLASS, "Thấp"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(Refusal),
    /// Windows từ chối, dù đã mở được tiến trình.
    Failed,
}

fn open(target: &Target, access: PROCESS_ACCESS_RIGHTS) -> Result<Checked, Failure> {
    open_all(std::slice::from_ref(target), access)
        .map_err(Failure::Refused)?
        .pop()
        .ok_or(Failure::Refused(Refusal::Gone))
}

/// Vị trí trong `PRIORITIES`. `None` khi không đọc được hoặc là mức không có ở đó.
pub fn priority(target: &Target) -> Option<usize> {
    let process = open(target, PROCESS_ACCESS_RIGHTS::default()).ok()?;
    // SAFETY: handle còn mở và có quyền hỏi thông tin.
    let class = unsafe { GetPriorityClass(process.process.get()) };
    PRIORITIES.iter().position(|(known, _)| known.0 == class)
}

pub fn set_priority(target: &Target, class: PROCESS_CREATION_FLAGS) -> Result<(), Failure> {
    let process = open(target, PROCESS_SET_INFORMATION)?;
    // SAFETY: handle còn mở, có quyền đổi, và đã qua mọi kiểm tra ở `guard`.
    unsafe { SetPriorityClass(process.process.get(), class) }.map_err(|_| Failure::Failed)
}

/// Các luồng CPU tiến trình được dùng, và các luồng máy có. Mỗi bit là một luồng.
pub fn affinity(target: &Target) -> Result<(usize, usize), Failure> {
    let process = open(target, PROCESS_ACCESS_RIGHTS::default())?;
    let (mut own, mut system) = (0, 0);
    // SAFETY: handle còn mở; hai biến nhận kết quả là biến cục bộ.
    unsafe { GetProcessAffinityMask(process.process.get(), &mut own, &mut system) }
        .map_err(|_| Failure::Failed)?;
    // Máy trên 64 luồng: Windows trả về 0 khi tiến trình dùng nhiều nhóm luồng.
    match own {
        0 => Err(Failure::Failed),
        own => Ok((own, system)),
    }
}

pub fn set_affinity(target: &Target, mask: usize) -> Result<(), Failure> {
    let process = open(target, PROCESS_SET_INFORMATION)?;
    // SAFETY: handle còn mở, có quyền đổi, và đã qua mọi kiểm tra ở `guard`.
    unsafe { SetProcessAffinityMask(process.process.get(), mask) }.map_err(|_| Failure::Failed)
}
