//! Phần không đụng tới Windows của tab Tăng tốc: cách ghi nhớ giá trị cũ và cách tính ngày.

/// Một giá trị trong registry, hoặc một cài đặt được coi như vậy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Number(u32),
    Text(String),
}

/// Ghi nhớ một giá trị thành chữ; `None` là trước đó không có.
pub fn encode(value: Option<&Value>) -> String {
    match value {
        None => "khong".to_owned(),
        Some(Value::Number(number)) => format!("so:{number}"),
        Some(Value::Text(text)) => format!("chu:{text}"),
    }
}

/// `None` khi phần ghi nhớ bị hỏng.
pub fn decode(text: &str) -> Option<Option<Value>> {
    if text == "khong" {
        return Some(None);
    }
    let value = match text.split_once(':')? {
        ("so", number) => Value::Number(number.parse().ok()?),
        ("chu", text) => Value::Text(text.to_owned()),
        _ => return None,
    };
    Some(Some(value))
}

/// Ngày tính từ 1/1/1970.
pub type Day = i64;

/// Thuật toán `days_from_civil`: <https://howardhinnant.github.io/date_algorithms.html>
pub fn day_of(year: i64, month: i64, day: i64) -> Day {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let in_era = year.rem_euclid(400);
    let in_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + in_era * 365 + in_era / 4 - in_era / 100 + in_year - 719_468
}

/// Năm, tháng, ngày.
pub fn date_of(day: Day) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let in_era = day.rem_euclid(146_097);
    let year = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * in_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    (year, month, in_year - (153 * shifted + 2) / 5 + 1)
}

/// Windows tính 35 ngày từ ngày bắt đầu ghi trong chính sách rồi tự chạy lại.
const PAUSE_DAYS: Day = 35;

/// Ngày bắt đầu cần ghi để việc tạm dừng hết sau `days` ngày nữa.
pub fn pause_start(today: Day, days: Day) -> String {
    let (year, month, day) = date_of(today - PAUSE_DAYS + days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Ngày hết tạm dừng. `None` khi chữ không đúng dạng năm-tháng-ngày.
pub fn pause_end(start: &str) -> Option<Day> {
    let mut parts = start.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let start = day_of(year, month, day);
    (parts.next().is_none() && date_of(start) == (year, month, day)).then_some(start + PAUSE_DAYS)
}

/// Ngày kiểu Việt Nam.
pub fn show(day: Day) -> String {
    let (year, month, day) = date_of(day);
    format!("{day}/{month}/{year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nho_va_doc_lai() {
        for value in [
            None,
            Some(Value::Number(0)),
            Some(Value::Number(u32::MAX)),
            Some(Value::Text(String::new())),
            Some(Value::Text("a:b khong".to_owned())),
        ] {
            assert_eq!(decode(&encode(value.as_ref())), Some(value));
        }
        for broken in ["", "so:", "so:-1", "so:a", "la:1"] {
            assert_eq!(decode(broken), None, "{broken}");
        }
    }

    #[test]
    fn doi_ngay() {
        assert_eq!(day_of(1970, 1, 1), 0);
        assert_eq!(day_of(2000, 3, 1), 11_017);
        for day in -800_000..800_000 {
            let (year, month, date) = date_of(day);
            assert_eq!(day_of(year, month, date), day);
        }
        assert_eq!(date_of(day_of(2028, 2, 28) + 1), (2028, 2, 29));
    }

    #[test]
    fn ngay_tam_dung() {
        let today = day_of(2026, 12, 26);
        assert_eq!(pause_start(today, 35), "2026-12-26");
        assert_eq!(pause_start(today, 7), "2026-11-28");
        assert_eq!(pause_end("2026-11-28"), Some(today + 7));
        assert_eq!(show(today + 7), "2/1/2027");
        for broken in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-30",
            "2026-1-1-1",
            "a-b-c",
        ] {
            assert_eq!(pause_end(broken), None, "{broken}");
        }
    }
}
