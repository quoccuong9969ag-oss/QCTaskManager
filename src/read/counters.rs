//! Bộ đếm hiệu năng PDH: ổ đĩa, đọc trang nhớ từ ổ đĩa, driver.
//!
//! Mở lần đầu có thể mất vài trăm mili giây nên phải gọi ở luồng đọc, không gọi ở luồng giao diện.

use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::core::{HSTRING, PCWSTR};

/// Một nhóm bộ đếm, tự đóng khi hết dùng.
pub struct Query(PDH_HQUERY);

#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);

impl Query {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: `query` là biến cục bộ; nguồn dữ liệu rỗng nghĩa là máy đang chạy.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        (status == 0).then_some(Self(query))
    }

    /// `path` là tên tiếng Anh, dùng được trên Windows mọi ngôn ngữ.
    pub fn add(&self, path: &str) -> Option<Counter> {
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: chuỗi và biến nhận kết quả còn sống trong lúc gọi.
        let status =
            unsafe { PdhAddEnglishCounterW(self.0, &HSTRING::from(path), 0, &mut counter) };
        (status == 0).then_some(Counter(counter))
    }

    /// Lần đầu chỉ làm mốc cho các bộ đếm cần hai lần đọc.
    pub fn collect(&self) -> bool {
        // SAFETY: nhóm bộ đếm còn mở.
        unsafe { PdhCollectQueryData(self.0) == 0 }
    }

    pub fn value(&self, counter: Counter) -> Option<f64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: bộ đếm thuộc nhóm đang mở; `value` là biến cục bộ.
        let status =
            unsafe { PdhGetFormattedCounterValue(counter.0, PDH_FMT_DOUBLE, None, &mut value) };
        (status == 0).then(|| number(&value))?
    }

    /// Giá trị của từng thành phần, như từng ổ đĩa. Bỏ thành phần không đọc được.
    pub fn values(&self, counter: Counter) -> Option<Vec<(String, f64)>> {
        let (mut size, mut count) = (0u32, 0u32);
        // Số thành phần có thể tăng giữa hai lần gọi, nên thử lại vài lần.
        for _ in 0..3 {
            let slots = (size as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); slots];
            size = size_of_val(items.as_slice()) as u32;
            // SAFETY: vùng nhớ đúng `size` byte. Tên thành phần nằm trong chính vùng nhớ này nên
            // chỉ được đọc khi `items` còn sống.
            unsafe {
                let target = (!items.is_empty()).then_some(items.as_mut_ptr());
                match PdhGetFormattedCounterArrayW(
                    counter.0,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    target,
                ) {
                    0 => {
                        let used = items.get(..count as usize)?;
                        return Some(
                            used.iter()
                                .filter_map(|item| {
                                    Some((crate::win::text(item.szName), number(&item.FmtValue)?))
                                })
                                .collect(),
                        );
                    }
                    PDH_MORE_DATA => {}
                    _ => return None,
                }
            }
        }
        None
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: nhóm bộ đếm chỉ đóng một lần; đóng nhóm là đóng mọi bộ đếm trong đó.
        unsafe { PdhCloseQuery(self.0) };
    }
}

fn number(value: &PDH_FMT_COUNTERVALUE) -> Option<f64> {
    let is_valid = matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA);
    // SAFETY: mọi lần đọc đều yêu cầu PDH_FMT_DOUBLE, nên trường này là trường được ghi.
    let number = unsafe { value.Anonymous.doubleValue };
    (is_valid && number.is_finite()).then_some(number)
}

#[derive(Debug, PartialEq)]
pub struct Disk {
    /// Số N trong `PhysicalDriveN`.
    pub number: Option<u32>,
    /// Chữ ổ, như `C: D:`. Rỗng khi ổ chưa gắn chữ.
    pub letters: String,
    pub busy: f64,
    /// Thời gian trung bình cho một lần đọc ghi.
    pub delay_ms: Option<f64>,
}

/// Số không đọc được là `None`, không bao giờ là 0.
pub struct Load {
    pub disks: Option<Vec<Disk>>,
    /// Số trang nhớ lấy từ ổ đĩa mỗi giây.
    pub pages_input: Option<f64>,
    /// % CPU của các driver cộng lại.
    pub drivers: Option<f64>,
}

/// Các bộ đếm cần cho tab Tiến trình và Vì sao chậm.
pub struct Counters {
    query: Query,
    idle: Option<Counter>,
    delay: Option<Counter>,
    pages_input: Option<Counter>,
    deferred: Option<Counter>,
    interrupt: Option<Counter>,
}

impl Counters {
    pub fn new() -> Option<Self> {
        let query = Query::new()?;
        let counters = Self {
            idle: query.add(r"\PhysicalDisk(*)\% Idle Time"),
            delay: query.add(r"\PhysicalDisk(*)\Avg. Disk sec/Transfer"),
            pages_input: query.add(r"\Memory\Pages Input/sec"),
            deferred: query.add(r"\Processor Information(_Total)\% DPC Time"),
            interrupt: query.add(r"\Processor Information(_Total)\% Interrupt Time"),
            query,
        };
        counters.query.collect();
        Some(counters)
    }

    pub fn read(&self) -> Load {
        if !self.query.collect() {
            return Load {
                disks: None,
                pages_input: None,
                drivers: None,
            };
        }
        let value = |counter: Option<Counter>| self.query.value(counter?);
        let values = |counter: Option<Counter>| self.query.values(counter?);
        Load {
            disks: values(self.idle).map(|idle| disks(idle, values(self.delay))),
            pages_input: value(self.pages_input),
            drivers: value(self.deferred)
                .zip(value(self.interrupt))
                .map(|(deferred, interrupt)| deferred + interrupt),
        }
    }
}

/// Tách `0 C: D:` thành số ổ và các chữ ổ.
pub fn disk_name(name: &str) -> (Option<u32>, String) {
    let (number, letters) = name.split_once(' ').unwrap_or((name, ""));
    (number.parse().ok(), letters.to_owned())
}

/// Ghép hai bộ đếm theo tên ổ, như `0 C: D:`. Bỏ dòng tổng.
fn disks(idle: Vec<(String, f64)>, delay: Option<Vec<(String, f64)>>) -> Vec<Disk> {
    idle.into_iter()
        .filter(|(name, _)| name != "_Total")
        .map(|(name, idle)| {
            let delay = delay.iter().flatten().find(|(other, _)| *other == name);
            let (number, letters) = disk_name(&name);
            Disk {
                number,
                letters,
                busy: (100.0 - idle).clamp(0.0, 100.0),
                delay_ms: delay.map(|(_, seconds)| seconds * 1000.0),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghep_ten_o() {
        let idle = vec![
            ("0 C: D:".to_owned(), 30.0),
            ("1".to_owned(), 104.0),
            ("_Total".to_owned(), 50.0),
        ];
        let found = disks(idle, Some(vec![("0 C: D:".to_owned(), 0.02)]));
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].number, &*found[0].letters), (Some(0), "C: D:"));
        assert_eq!((found[0].busy, found[0].delay_ms), (70.0, Some(20.0)));
        assert_eq!((found[1].busy, found[1].delay_ms), (0.0, None));
    }

    #[test]
    fn doc_duoc_tren_may_nay() {
        let counters = Counters::new().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let load = counters.read();
        assert!(!load.disks.unwrap().is_empty());
        assert!(load.pages_input.is_some());
        assert!(load.drivers.is_some_and(|value| value < 100.0));
    }

    #[test]
    fn bo_dem_khong_co_thi_la_none() {
        let query = Query::new().unwrap();
        assert!(query.add(r"\Khong co\bo dem").is_none());
    }
}
