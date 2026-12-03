//! Adversarial tests added on top of the spec (VERIFY phase): substituted accounts, forged
//! accounts, garbage proofs, overflow, maximum sizes. Named adv_* so they are never confused with
//! the spec tests req_*.
use crate::common::*;
use crate::uc04_deposit::pool_s1000_v1100;
use anchor_lang::system_program;

const PACKET: usize = 1232;

#[test]
fn adv_max_size_transactions_fit_one_packet() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    // Draw: compute budget + Ed25519 + draw_loan.
    let a = w.make_draw(&p, &DrawSpec { amount: u(10), salt: 50, ..Default::default() });
    let out = w.send_draw(&p, &a).expect("draw");
    println!("draw tx bytes: {}", out.tx.len());
    assert!(out.tx.len() <= PACKET, "draw tx {} bytes", out.tx.len());
    // Withdraw with the largest allowed encrypted change note.
    let mut x = w.make_withdraw(&p, &note, &WSpec { w: u(1), fee: 1, ..Default::default() });
    x.encrypted_note = vec![7u8; MAX_NOTE_LEN];
    let (_, out) = w.send_withdraw(&mut p, &x, Who::Rel).expect("withdraw with 256-byte note");
    println!("withdraw tx bytes (256-byte note): {}", out.tx.len());
    assert!(out.tx.len() <= PACKET, "withdraw tx {} bytes", out.tx.len());
}

#[test]
fn adv_garbage_proofs_refused() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let a = w.make_draw(&p, &DrawSpec { amount: u(10), salt: 60, ..Default::default() });
    for proof in [Groth16Proof { a: [0; 64], b: [0; 128], c: [0; 64] }, Groth16Proof { a: [0xff; 64], b: [0x11; 128], c: [0x22; 64] }] {
        let mut x = a.clone();
        x.proof = proof.clone();
        assert_err(w.send_draw(&p, &x), 6017);
        let mut y = w.make_withdraw(&p, &note, &WSpec { w: u(1), ..Default::default() });
        y.proof = proof;
        assert_err(w.send_withdraw(&mut p, &y, Who::Rel), 6017);
    }
    // A valid draw proof is not a withdraw proof.
    let mut y = w.make_withdraw(&p, &note, &WSpec { w: u(1), ..Default::default() });
    y.proof = a.proof.clone();
    assert_err(w.send_withdraw(&mut p, &y, Who::Rel), 6017);
}

#[test]
fn adv_zero_root_never_known() {
    // Unused slots of the root ring hold 32 zero bytes; a zero root must not match them.
    let mut w = World::new();
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(100));
    let mut x = w.make_withdraw(&p, &note, &WSpec { w: u(1), ..Default::default() });
    x.root = [0u8; 32];
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6019);
}

#[test]
fn adv_other_pools_tree_refused() {
    let mut w = World::new();
    let mut p = w.q1();
    let q2 = w.q2();
    let mut ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 1), vec![]);
    ix.accounts[2].pubkey = q2.tree;
    assert_err(w.send_ix(ix, Who::Inv), 2006); // ConstraintSeeds
    let note = w.deposited(&mut p, Who::Inv, u(100));
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(1), ..Default::default() });
    let mut ix = w.ix_withdraw(&p, &a, w.key(Who::Rel));
    ix.accounts[2].pubkey = q2.tree;
    assert_err(w.send(vec![World::cu_ix(400_000), ix], Who::Rel), 2006);
}

#[test]
fn adv_forged_loan_accounts_refused() {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(1_000));
    let a = w.drawn(&p, &DrawSpec { amount: u(100), ..Default::default() });
    let real = w.loan_pda(&p.key, &a.loan_commitment);
    let acc = w.svm.get_account(&real).unwrap();
    // Same bytes, owned by the System program: wrong owner.
    let fake = Pubkey::new_unique();
    let mut f = acc.clone();
    f.owner = system_program::ID;
    w.svm.set_account(fake, f).unwrap();
    assert_err(w.send_ix(w.ix_repay(&p.key, fake, Who::Inv2, u(100)), Who::Inv2), 3007);
    // Same bytes, owned by the program, but not at the PDA its fields name.
    let fake2 = Pubkey::new_unique();
    w.svm.set_account(fake2, acc).unwrap();
    assert_err(w.send_ix(w.ix_repay(&p.key, fake2, Who::Inv2, u(100)), Who::Inv2), 2006);
    w.repay(&p, &a.loan_commitment, Who::Inv2, u(100)).expect("the real record");
}

#[test]
fn adv_share_math_overflow_refused() {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(1));
    let mut s = w.pool_state(&p);
    s.total_shares = u64::MAX - 10; // S huge, V = 1 USDC
    w.set_pool_state(&p, &s);
    let ix = w.ix_deposit(&p, Who::Inv, u(1_000), secret("i", 9), vec![]);
    assert_err(w.send_ix(ix, Who::Inv), 6032);
}

#[test]
fn adv_payout_to_the_vault_harms_only_the_sender() {
    // A withdrawer may (foolishly) name the vault as recipient: the shares burn, the USDC stays in
    // the vault untracked (a donation). Other holders' share price must not fall, idle <= vault.
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let s0 = w.pool_state(&p);
    let fee_to = w.usdc_ata(Who::Rel);
    let a = w.make_withdraw_to(&p, &note, &WSpec { w: u(100), ..Default::default() }, p.vault, fee_to);
    w.send_withdraw(&mut p, &a, Who::Rel).expect("withdraw to the vault");
    let s1 = w.pool_state(&p);
    assert!(price_not_lower(s0.idle_usdc + s0.total_outstanding, s0.total_shares, s1.idle_usdc + s1.total_outstanding, s1.total_shares));
    assert!(s1.idle_usdc <= w.vault_bal(&p));
}

#[test]
fn adv_foreign_grant_refused() {
    let mut w = World::new();
    let p = w.q1();
    let x = x25519_pub(&auditor_secret(1));
    let ix = w.ix_grant(&p, Who::Adm, w.key(Who::Aud), x, vec![1; 104]);
    w.send_ix(ix, Who::Adm).unwrap();
    // Aud2 presents Aud's grant.
    let grant = w.grant_pda(&p.key, &w.key(Who::Aud));
    w.fund(Who::Aud2, 1_000_000_000, 0);
    let ix = w.ix_audit(&p, Who::Aud2, grant, [5; 32]);
    assert_err(w.send_ix(ix, Who::Aud2), 6033);
    // A program-owned account that is not a grant (the pool itself).
    let ix = w.ix_audit(&p, Who::Aud, p.key, [5; 32]);
    assert_err(w.send_ix(ix, Who::Aud), 6033);
}
