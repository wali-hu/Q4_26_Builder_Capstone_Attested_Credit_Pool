//! Spec tests for docs/SPEC.md: one `req_NN_*` test per requirement, plus the rules fuzz.
//! The program .so must be built first (`anchor build`).
mod common;
mod fuzz;
mod rules;
mod uc01_create;
mod uc02_deposit;
mod uc03_request;
mod uc04_attest;
mod uc05_approve;
mod uc06_draw;
mod uc07_repay;
mod uc08_withdraw;
mod uc09_write_off;
