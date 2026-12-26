//! Cây tiến trình: một tiến trình cùng mọi tiến trình do nó mở.

use super::{Key, Process};

/// `root` và mọi con cháu của nó, `root` đứng đầu. Rỗng nếu `root` không còn.
///
/// Windows dùng lại PID, nên tiến trình tạo trước "cha" của nó thì không phải con thật.
pub fn of(root: Key, processes: &[Process]) -> Vec<&Process> {
    let mut found: Vec<&Process> = processes.iter().filter(|p| p.key == root).collect();
    let mut next = 0;
    while let Some(parent) = found.get(next).map(|process| process.key) {
        next += 1;
        for child in processes {
            let is_child = child.parent == parent.pid
                && child.key.created >= parent.created
                && found.iter().all(|known| known.key != child.key);
            if is_child {
                found.push(child);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::process;

    #[test]
    fn lay_ca_chau_va_bo_con_gia() {
        let child = |pid, created, parent| Process {
            parent,
            ..process(pid, created, "a", 0)
        };
        let list = [
            child(10, 5, 1),
            child(11, 6, 10),
            child(12, 7, 11),
            child(13, 2, 10), // Tạo trước tiến trình 10: PID 10 trước kia là app khác.
            child(14, 9, 14), // Tự nhận mình là cha.
        ];
        let pids = |pid, created| -> Vec<u32> {
            let found = of(Key { pid, created }, &list);
            found.iter().map(|process| process.key.pid).collect()
        };
        assert_eq!(pids(10, 5), [10, 11, 12]);
        assert_eq!(pids(14, 9), [14]);
        assert!(pids(10, 6).is_empty());
    }
}
