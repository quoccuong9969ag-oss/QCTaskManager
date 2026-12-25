//! Đổi số thành chữ và mức tô màu cho các cột.

use super::Rates;

const MB: f64 = 1024.0 * 1024.0;
pub const WAITING: &str = "…";
pub const UNKNOWN: &str = "Không đọc được";

/// Một chữ số thập phân, viết theo kiểu Việt Nam: `2.104,5`.
fn decimal(value: f64) -> String {
    let tenths = (value.max(0.0) * 10.0).round() as u64;
    match tenths % 10 {
        0 => whole(tenths / 10),
        rest => format!("{},{rest}", whole(tenths / 10)),
    }
}

fn whole(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

pub fn cpu(rates: Option<Rates>) -> String {
    rates.map_or(WAITING.to_owned(), |r| format!("{}%", decimal(r.cpu)))
}

pub fn memory(bytes: u64) -> String {
    let mb = bytes as f64 / MB;
    if mb < 10.0 {
        format!("{} MB", decimal(mb))
    } else {
        format!("{} MB", whole(mb.round() as u64))
    }
}

pub fn transfer(rates: Option<Rates>) -> String {
    rates.map_or(WAITING.to_owned(), |r| {
        format!("{} MB/giây", decimal((r.read + r.written) / MB))
    })
}

/// Phần trăm của cả máy ở đầu cột.
pub fn percent(value: Option<f64>) -> String {
    value.map_or(UNKNOWN.to_owned(), |v| {
        format!("{:.0}%", v.clamp(0.0, 100.0))
    })
}

/// Mức tô màu từ 0 (nhạt nhất) tới 4.
fn level(value: f64, steps: [f64; 4]) -> usize {
    steps.iter().filter(|&&step| value >= step).count()
}

/// Ngưỡng CPU tính theo % của một luồng, vì máy nhiều luồng thì một app chỉ chiếm được số nhỏ.
pub fn cpu_level(rates: Option<Rates>, threads: u32) -> usize {
    let share = rates.map_or(0.0, |r| r.cpu * f64::from(threads));
    level(share, [2.0, 20.0, 50.0, 90.0])
}

pub fn memory_level(bytes: u64, total: u64) -> usize {
    let share = if total == 0 {
        0.0
    } else {
        bytes as f64 / total as f64 * 100.0
    };
    level(share, [1.0, 4.0, 10.0, 25.0])
}

pub fn transfer_level(rates: Option<Rates>) -> usize {
    let mb = rates.map_or(0.0, |r| (r.read + r.written) / MB);
    level(mb, [0.1, 1.0, 10.0, 50.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates(cpu: f64, read: f64) -> Option<Rates> {
        Some(Rates {
            cpu,
            read,
            written: 0.0,
        })
    }

    #[test]
    fn viet_so() {
        assert_eq!(cpu(rates(12.14, 0.0)), "12,1%");
        assert_eq!(cpu(rates(0.0, 0.0)), "0%");
        assert_eq!(cpu(None), WAITING);
        assert_eq!(memory(2104 << 20), "2.104 MB");
        assert_eq!(memory(3 << 19), "1,5 MB");
        assert_eq!(memory(1_234_567 << 20), "1.234.567 MB");
        assert_eq!(transfer(rates(0.0, 0.3 * MB)), "0,3 MB/giây");
        assert_eq!(percent(Some(33.6)), "34%");
        assert_eq!(percent(None), UNKNOWN);
    }

    #[test]
    fn muc_mau_theo_so_luong() {
        // Một app chạy hết một luồng thì đậm nhất, dù máy có mấy luồng.
        for threads in [2, 4, 16] {
            assert_eq!(
                cpu_level(rates(100.0 / f64::from(threads), 0.0), threads),
                4
            );
        }
        assert_eq!(cpu_level(None, 4), 0);
        assert_eq!(memory_level(1, 0), 0);
        assert_eq!(memory_level(100, 1000), 3);
        assert_eq!(transfer_level(rates(0.0, 0.0)), 0);
    }
}
