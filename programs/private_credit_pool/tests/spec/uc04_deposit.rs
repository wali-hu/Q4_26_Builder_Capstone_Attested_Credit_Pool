//! UC-04 Deposit USDC (IX-104).
use crate::common::*;

/// Q1 with 1,000 deposited, a 1,000 loan drawn and repaid with 1,100: S = 1,000, V = 1,100.
pub fn pool_s1000_v1100(w: &mut World) -> (PoolRef, Note) {
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(1_000));
    let a = w.drawn(&p, &DrawSpec { amount: u(1_000), collateral: u(10_000), ..Default::default() });
    w.repay(&p, &a.loan_commitment, Who::Inv2, u(1_100)).unwrap();
    let s = w.pool_state(&p);
    assert_eq!((s.total_shares, s.idle_usdc + s.total_outstanding), (u(1_000), u(1_100)));
    (p, note)
}

#[test]
fn req_112_first_deposit_inserts_note() {
    let mut w = World::new();
    let p = w.q1();
    let (n, r) = (secret("n", 900), secret("r", 900));
    let inner = h(&[n, r]);
    let inv_before = w.usdc_of(Who::Inv);
    let ix = w.ix_deposit(&p, Who::Inv, u(1_000), inner, vec![1u8; 32]);
    let out = w.send_ix(ix, Who::Inv).unwrap();
    let s = w.pool_state(&p);
    assert_eq!(s.total_shares, u(1_000), "first deposit: shares = amount");
    assert_eq!(s.idle_usdc, u(1_000));
    assert_eq!(w.vault_bal(&p), u(1_000));
    assert_eq!(w.usdc_of(Who::Inv), inv_before - u(1_000));
    let commitment = h(&[fe(u(1_000)), inner]);
    let mut mirror = Tree::new(TREE_DEPTH);
    mirror.leaves.push(commitment);
    let t = w.tree_state(&p);
    assert_eq!(t.next_index, 1);
    assert_eq!(t.root_index, 1, "new root added to history");
    assert_eq!(t.roots[1], mirror.root(), "on-chain root equals circomlibjs-compatible root");
    assert_eq!(t.roots[0], zeros(TREE_DEPTH)[TREE_DEPTH], "old root kept");
    let ev = events::<NoteCreated>(&out.logs);
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].pool, ev[0].commitment, ev[0].leaf_index), (p.key, commitment, 0));
}

#[test]
fn req_113_later_deposit_shares_floor() {
    let mut w = World::new();
    let (mut p, _) = pool_s1000_v1100(&mut w);
    let before = w.pool_state(&p).total_shares;
    w.deposited(&mut p, Who::Inv2, u(550));
    assert_eq!(w.pool_state(&p).total_shares - before, u(500));
    // Non-exact ratio rounds down: floor((550e6 + 1) * 1000 / 1100) = 500e6.
    let before = w.pool_state(&p).total_shares;
    let v = w.value(&p);
    w.deposited(&mut p, Who::Inv2, u(550) + 1);
    let minted = w.pool_state(&p).total_shares - before;
    assert_eq!(minted as u128, ((u(550) + 1) as u128 * before as u128) / v as u128);
    assert_eq!(minted, u(500));
}

#[test]
fn req_114_zero_amount_zero_shares_dead_pool_refused() {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, 1);
    assert_eq!(w.pool_state(&p).total_shares, 1);
    assert_err(w.deposit(&mut p, Who::Inv, 0), 6004);

    let mut w2 = World::new();
    let (mut q, _) = pool_s1000_v1100(&mut w2);
    assert_err(w2.deposit(&mut q, Who::Inv2, 1), 6005);

    // Every loan written off, nothing idle: S > 0, V = 0.
    let mut w3 = World::new();
    let mut d = w3.q1();
    w3.deposited(&mut d, Who::Inv, u(1_000));
    let a = w3.drawn(&d, &DrawSpec { amount: u(1_000), ..Default::default() });
    let due = w3.loan_state(&d.key, &a.loan_commitment).due_at;
    w3.set_time(due + 1);
    w3.write_off(&d, &a.loan_commitment, Who::Adm).unwrap();
    let s = w3.pool_state(&d);
    assert_eq!((s.total_shares, s.idle_usdc + s.total_outstanding), (u(1_000), 0));
    assert_err(w3.deposit(&mut d, Who::Inv2, u(100)), 6006);
}

#[test]
fn req_115_inner_must_be_field_element() {
    let mut w = World::new();
    let p = w.q1();
    let mut r_minus_1 = R;
    r_minus_1[31] -= 1;
    let ix = w.ix_deposit(&p, Who::Inv, u(10), r_minus_1, vec![]);
    w.send_ix(ix, Who::Inv).expect("r - 1");
    let ix = w.ix_deposit(&p, Who::Inv, u(10), R, vec![]);
    assert_err(w.send_ix(ix, Who::Inv), 6011);
}

#[test]
fn req_116_encrypted_note_emitted_and_capped() {
    let mut w = World::new();
    let p = w.q1();
    let note = vec![0x5a; MAX_NOTE_LEN];
    let ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 1), note.clone());
    let out = w.send_ix(ix, Who::Inv).unwrap();
    let ev = events::<NoteCreated>(&out.logs);
    assert_eq!(ev[0].encrypted_note, note);
    let ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 2), vec![0x5a; MAX_NOTE_LEN + 1]);
    assert_err(w.send_ix(ix, Who::Inv), 6028);
}

#[test]
fn req_117_full_tree_refused() {
    let mut w = World::new();
    let p = w.q1();
    let mut t = w.tree_state(&p);
    t.next_index = (1u32 << TREE_DEPTH) - 1;
    w.set_tree_state(&p, &t);
    let ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 1), vec![]);
    w.send_ix(ix, Who::Inv).expect("last leaf");
    assert_eq!(w.tree_state(&p).next_index, 1u32 << TREE_DEPTH);
    let ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 2), vec![]);
    assert_err(w.send_ix(ix, Who::Inv), 6030);
}

#[test]
fn req_118_mint_and_vault_bound_to_pool() {
    let mut w = World::new();
    let p = w.q1();
    let q2 = w.q2();
    let other = w.other_mint();
    let ix = w.ix_deposit_with(&p, Who::Inv, u(10), secret("i", 1), vec![], other, p.vault);
    assert_err(w.send_ix(ix, Who::Inv), 6027);
    let ix = w.ix_deposit_with(&p, Who::Inv, u(10), secret("i", 2), vec![], p.mint, q2.vault);
    assert_err(w.send_ix(ix, Who::Inv), 6026);
    let ix = w.ix_deposit(&p, Who::Inv, u(10), secret("i", 3), vec![]);
    w.send_ix(ix, Who::Inv).expect("own mint and vault");
}
