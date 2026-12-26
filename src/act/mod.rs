//! Nơi duy nhất được đóng app khác. Mọi hành động đều kiểm tra lại tiến trình ngay trước khi làm.

pub mod close;
pub mod explorer;
mod guard;
pub mod run;
pub mod tune;

pub use guard::{Refusal, Target, check};
