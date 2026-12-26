//! Ghi nhớ giá trị cũ, đổi, và trả lại.

use super::Failure;
use super::place::{Place, Unreadable};
use crate::act::registry;
use crate::model::tweak::{Value, decode, encode};
use crate::win::registry::{Hive, lookup};

const PARENT: &str = r"SOFTWARE\QCTaskManager";
const FOLDER: &str = r"SOFTWARE\QCTaskManager\HoanTac";

struct Backup {
    old: Option<Value>,
    /// Giá trị app đã ghi.
    new: Option<Value>,
}

pub enum Undo {
    /// App không giữ gì, hoặc giá trị đã trở lại như cũ.
    Nothing,
    /// Giá trị hiện tại vẫn là cái app ghi. Kèm giá trị cũ.
    Ready(Option<Value>),
    /// Nơi khác đã đổi. Kèm giá trị cũ.
    Changed(Option<Value>),
}

fn hive(place: Place) -> Hive {
    match place.is_machine() {
        true => Hive::LocalMachine,
        false => Hive::CurrentUser,
    }
}

fn names(place: Place) -> [String; 2] {
    [place.id().to_owned(), format!("{}.Moi", place.id())]
}

fn load(place: Place) -> Result<Option<Backup>, Unreadable> {
    let [old, new] = names(place).map(|name| lookup(hive(place), FOLDER, &name));
    let read = |value| match value {
        Value::Text(text) => decode(&text).ok_or(Unreadable),
        Value::Number(_) => Err(Unreadable),
    };
    match (old, new) {
        // Ghi dở: `old` được ghi trước, và giá trị chỉ bị đổi khi đã có đủ cả hai.
        (Ok(_), Ok(None)) => Ok(None),
        (Ok(Some(old)), Ok(Some(new))) => Ok(Some(Backup {
            old: read(old)?,
            new: read(new)?,
        })),
        _ => Err(Unreadable),
    }
}

fn save(place: Place, backup: &Backup) -> Result<(), Unreadable> {
    let [old, new] = names(place);
    let write = |name: &str, value: &Option<Value>| {
        let text = encode(value.as_ref());
        registry::write_text(hive(place), FOLDER, name, &text).map_err(|_| Unreadable)?;
        match lookup(hive(place), FOLDER, name) {
            Ok(Some(Value::Text(saved))) if saved == text => Ok(()),
            _ => Err(Unreadable),
        }
    };
    write(&old, &backup.old)?;
    write(&new, &backup.new)
}

/// Thôi ghi nhớ. Không đổi giá trị hiện tại.
pub fn forget(place: Place) {
    // Xoá `new` trước: chỉ còn `old` thì coi như không ghi nhớ gì.
    for name in names(place).iter().rev() {
        let _ = registry::remove_value(hive(place), FOLDER, name);
    }
    let _ = registry::remove_empty_key(hive(place), FOLDER);
    let _ = registry::remove_empty_key(hive(place), PARENT);
}

pub fn undo(place: Place) -> Result<Undo, Unreadable> {
    let Some(backup) = load(place)? else {
        return Ok(Undo::Nothing);
    };
    let now = place.read()?;
    Ok(if now == backup.new {
        Undo::Ready(backup.old)
    } else if now == backup.old {
        Undo::Nothing
    } else {
        Undo::Changed(backup.old)
    })
}

/// Ghi `target` vào mọi chỗ. Một chỗ không được thì trả lại hết.
pub fn apply(places: &[Place], target: &Value) -> Result<(), Failure> {
    let mut done: Vec<(Place, Option<Value>)> = Vec::new();
    for place in places {
        match set(*place, target) {
            Ok(Some(before)) => done.push((*place, before)),
            Ok(None) => {}
            Err(failure) => {
                for (place, before) in done.into_iter().rev() {
                    if put(place, before.as_ref()).is_err() {
                        return Err(Failure::NotUndone);
                    }
                    forget(place);
                }
                return Err(failure);
            }
        }
    }
    Ok(())
}

/// Trả về giá trị ngay trước khi đổi; `Ok(None)` khi không phải đổi gì.
#[allow(clippy::option_option)]
fn set(place: Place, target: &Value) -> Result<Option<Option<Value>>, Failure> {
    let not_saved = |_| Failure::NotSaved;
    let now = place.read().map_err(not_saved)?;
    if now.as_ref() == Some(target) {
        return Ok(None);
    }
    // Gia hạn: giữ giá trị từ trước lần bật đầu tiên.
    let old = match undo(place).map_err(not_saved)? {
        Undo::Ready(old) => old,
        Undo::Nothing => now.clone(),
        Undo::Changed(_) => return Err(Failure::NotAllowed),
    };
    let is_renewal = old != now;
    let new = Some(target.clone());
    if save(place, &Backup { old, new }).is_err() {
        if !is_renewal {
            forget(place);
        }
        return Err(Failure::NotSaved);
    }
    if put(place, Some(target)).is_err() {
        if put(place, now.as_ref()).is_err() {
            return Err(Failure::NotUndone);
        }
        if !is_renewal {
            forget(place);
        }
        return Err(Failure::NotSaved);
    }
    Ok(Some(now))
}

pub fn revert(place: Place, is_forced: bool) -> Result<(), Failure> {
    let old = match undo(place).map_err(|_| Failure::NotUndone)? {
        Undo::Nothing => {
            forget(place);
            return Ok(());
        }
        Undo::Changed(_) if !is_forced => return Err(Failure::Changed),
        Undo::Changed(old) | Undo::Ready(old) => old,
    };
    put(place, old.as_ref()).map_err(|_| Failure::NotUndone)?;
    forget(place);
    Ok(())
}

/// Ghi rồi đọc lại.
fn put(place: Place, value: Option<&Value>) -> Result<(), Unreadable> {
    place.write(value)?;
    if value.is_none()
        && let Some((hive, path, _)) = place.registry()
    {
        // Khoá do app tạo thì không để lại khi đã trống.
        let _ = registry::remove_empty_key(hive, path);
    }
    match place.read()?.as_ref() == value {
        true => Ok(()),
        false => Err(Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::registry::{Key, View};

    fn now(place: Place) -> Option<Value> {
        place.read().unwrap()
    }

    /// Khoá thử riêng, không đụng cài đặt thật. Một bài thử duy nhất dùng `Place::Test`.
    #[test]
    fn bat_va_hoan_tac() {
        let place = Place::Test;
        let (hive, path, _) = place.registry().unwrap();
        let target = Value::Number(0);
        let has_key = || Key::open(hive, path, View::Bits64).is_some();
        let has_backup = || matches!(load(place), Ok(Some(_)));
        for old in [
            None,
            Some(Value::Number(1)),
            Some(Value::Text("cũ".to_owned())),
        ] {
            place.write(old.as_ref()).unwrap();
            apply(&[place], &target).unwrap();
            assert_eq!(now(place), Some(target.clone()));
            assert!(has_backup());

            // Gia hạn vẫn giữ giá trị từ trước lần bật đầu.
            apply(&[place], &Value::Number(5)).unwrap();
            assert_eq!(now(place), Some(Value::Number(5)));

            // Nơi khác đổi: không tự trả lại, không bật đè.
            place.write(Some(&Value::Number(9))).unwrap();
            assert!(matches!(undo(place), Ok(Undo::Changed(_))));
            assert_eq!(revert(place, false), Err(Failure::Changed));
            assert_eq!(apply(&[place], &target), Err(Failure::NotAllowed));
            assert_eq!(now(place), Some(Value::Number(9)));
            assert!(has_backup());

            revert(place, true).unwrap();
            assert_eq!(now(place), old);
            assert!(!has_backup());
            revert(place, false).unwrap();
            assert_eq!(now(place), old);
        }
        // Trước đó không có thì khoá do app tạo cũng mất.
        place.write(None).unwrap();
        let _ = registry::remove_empty_key(hive, path);
        apply(&[place], &target).unwrap();
        assert!(has_key());
        revert(place, false).unwrap();
        assert!(!has_key());

        // Đã đúng mức thì không đổi và không ghi nhớ.
        place.write(Some(&target)).unwrap();
        apply(&[place], &target).unwrap();
        assert!(!has_backup());

        // Phần ghi nhớ hỏng thì không đoán.
        for name in names(place) {
            registry::write_text(hive, FOLDER, &name, "hỏng").unwrap();
        }
        assert!(undo(place).is_err());
        assert_eq!(revert(place, true), Err(Failure::NotUndone));
        assert_eq!(now(place), Some(target));
        forget(place);
        place.write(None).unwrap();
        let _ = registry::remove_empty_key(hive, path);
        let _ = registry::remove_empty_key(hive, r"Software\QCTaskManager\Test\TangToc\Cha");
        let _ = registry::remove_empty_key(hive, r"Software\QCTaskManager\Test\TangToc");
    }

    /// Đổi cài đặt thật, nên chỉ chạy trên máy ảo của GitHub. Máy ảo không có Game Bar và bảo vệ nhân,
    /// nên đây là chỗ duy nhất thử việc ghi của hai mục đó.
    #[test]
    fn cai_dat_that_tren_may_ao() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let high = Value::Text(super::super::system::HIGH_PERFORMANCE.to_owned());
        let balanced = Value::Text("381B4222-F694-41F0-9685-FF5BB260DF2E".to_owned());
        let zero = Value::Number(0);
        let one = Some(Value::Number(1));
        let date = Value::Text("2026-01-31".to_owned());
        for (place, old, target) in [
            (Place::Power, Some(balanced), high),
            (Place::ClientAnimation, one.clone(), zero.clone()),
            (Place::WindowAnimation, one.clone(), zero.clone()),
            (Place::Transparency, one.clone(), zero.clone()),
            (Place::Transparency, None, zero.clone()),
            (Place::GameBar, None, zero.clone()),
            (Place::PauseUpdate, None, date),
            (Place::MemoryIntegrity, None, zero.clone()),
            (Place::MemoryIntegrity, one, zero),
        ] {
            let before = now(place);
            put(place, old.as_ref()).unwrap();
            apply(&[place], &target).unwrap();
            assert_eq!(now(place), Some(target), "{place:?}");
            revert(place, false).unwrap();
            assert_eq!(now(place), old, "{place:?}");
            assert!(load(place).unwrap().is_none());
            put(place, before.as_ref()).unwrap();
            println!("{place:?}: {before:?}, đổi và hoàn tác được");
        }
    }
}
