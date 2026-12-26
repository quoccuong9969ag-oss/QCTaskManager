//! Nơi duy nhất được đóng app khác, đổi dịch vụ, app khởi động và phiên người dùng. Mọi hành động đều
//! kiểm tra lại đối tượng ngay trước khi làm.

pub mod close;
pub mod explorer;
mod guard;
pub mod registry;
pub mod run;
pub mod service;
pub mod session;
pub mod startup;
pub mod tune;

pub use guard::{Refusal, Target, check};
