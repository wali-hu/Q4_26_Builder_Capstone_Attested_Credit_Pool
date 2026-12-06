//! Verifying keys generated from zk/keys/*_vk.json by zk/scripts/setup.mjs (REQ-149).
pub mod draw;
pub mod withdraw;

pub use draw::DRAW_VK;
pub use withdraw::WITHDRAW_VK;
