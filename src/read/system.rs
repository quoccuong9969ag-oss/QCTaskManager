//! Số liệu của cả máy: CPU, RAM, bộ nhớ cam kết, dung lượng ổ C, loại ổ đĩa.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetSystemTimes,
};
use windows::core::{HSTRING, Result};

use crate::model::CpuTimes;
use crate::model::performance::Memory;
use crate::win::handle::Handle;

/// Số luồng CPU, không bao giờ là 0.
pub fn threads() -> u32 {
    // SAFETY: hàm chỉ nhận một số.
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}

pub fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub fn cpu_times() -> Result<CpuTimes> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: ba biến cục bộ còn sống trong lúc gọi.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }?;
    Ok(CpuTimes {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

pub fn memory() -> Result<Memory> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info = PERFORMANCE_INFORMATION {
        cb: size,
        ..Default::default()
    };
    // SAFETY: hai cấu trúc đã khai báo đúng kích thước và còn sống trong lúc gọi.
    unsafe {
        GlobalMemoryStatusEx(&mut status)?;
        GetPerformanceInfo(&mut info, size)?;
    }
    Ok(Memory {
        total: status.ullTotalPhys,
        free: status.ullAvailPhys,
        commit: (info.CommitTotal * info.PageSize) as u64,
        commit_limit: (info.CommitLimit * info.PageSize) as u64,
        paged_pool: (info.KernelPaged * info.PageSize) as u64,
        nonpaged_pool: (info.KernelNonpaged * info.PageSize) as u64,
        processes: info.ProcessCount,
        threads: info.ThreadCount,
        handles: info.HandleCount,
        cached: None,
        modified: None,
    })
}

/// Tổng và phần còn trống của ổ chứa Windows, tính bằng byte.
pub fn system_drive() -> Result<(u64, u64)> {
    let folder = crate::win::windows_folder().unwrap_or_else(|| r"C:\Windows".to_owned());
    let root = HSTRING::from(folder.get(..3).unwrap_or(r"C:\"));
    let (mut total, mut free) = (0, 0);
    // SAFETY: các biến cục bộ và chuỗi còn sống trong lúc gọi.
    unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }?;
    Ok((total, free))
}

/// `true` là HDD, `false` là SSD. Lỗi nghĩa là ổ không trả lời.
pub fn is_spinning(disk: u32) -> Result<bool> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let name = HSTRING::from(format!(r"\\.\PhysicalDrive{disk}"));
    // SAFETY: mở với quyền truy cập 0, chỉ để hỏi thông tin; hai cấu trúc còn sống và được truyền
    // kèm đúng kích thước.
    unsafe {
        let device = Handle::new(CreateFileW(
            &name,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES::default(),
            None,
        )?);
        DeviceIoControl(
            device.get(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            size_of_val(&query) as u32,
            Some((&raw mut answer).cast()),
            size_of_val(&answer) as u32,
            Some(&mut 0),
            None,
        )?;
    }
    Ok(answer.IncursSeekPenalty != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_cua_may_hop_ly() {
        let memory = memory().unwrap();
        assert!(memory.free > 0 && memory.free < memory.total);
        assert!(memory.commit > 0 && memory.commit <= memory.commit_limit);
        let (total, free) = system_drive().unwrap();
        assert!(free > 0 && free < total);
        let times = cpu_times().unwrap();
        assert!(times.kernel >= times.idle && times.idle > 0);
    }
}
