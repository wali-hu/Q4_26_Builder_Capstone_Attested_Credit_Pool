//! VERIFY (Day 7): adversarial tests on top of the spec tests, plus compute units per instruction.
//! The spec tests (tests/spec) are not touched; their world (common.rs) is reused as is.
//! Run: `anchor build --no-idl && cargo test --test verify -- --nocapture`
#[path = "../spec/common.rs"]
mod common;

mod adv;
mod cu;
mod forged;
mod known_limits;
mod limits;
mod shares;
mod vault;
mod wrong_pool;
