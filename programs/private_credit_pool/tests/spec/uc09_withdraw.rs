//! UC-09 Withdraw principal and yield (IX-111).
use crate::common::*;
use crate::uc04_deposit::pool_s1000_v1100;

#[test]
fn req_140_withdraw_pays_and_reinserts_change() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let (rcp0, rel0) = (w.usdc_of(Who::Rcp), w.usdc_of(Who::Rel));
    let s0 = w.pool_state(&p);
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(400), fee: u(1), ..Default::default() });
    let (change, out) = w.send_withdraw(&mut p, &a, Who::Rel).expect("valid withdraw");
    assert_eq!(w.usdc_of(Who::Rcp) - rcp0, u(439));
    assert_eq!(w.usdc_of(Who::Rel) - rel0, u(1));
    let s = w.pool_state(&p);
    assert_eq!(s.total_shares, s0.total_shares - u(400));
    assert_eq!(s.idle_usdc, s0.idle_usdc - u(440));
    let nf: NullifierRecord = w.account(&w.nullifier_pda(&p.key, &note.nullifier_hash()));
    assert_eq!(nf.pool, p.key);
    assert_eq!(change.leaf_index, 1);
    assert_eq!(w.tree_state(&p).next_index, 2);
    assert_eq!(w.chain_root(&p), p.notes.root(), "change commitment inserted at the next leaf");
    let spent = events::<NoteSpent>(&out.logs);
    assert_eq!((spent[0].nullifier_hash, spent[0].withdraw_shares, spent[0].payout), (note.nullifier_hash(), u(400), u(440)));
    let created = events::<NoteCreated>(&out.logs);
    assert_eq!((created[0].commitment, created[0].leaf_index), (a.change_commitment, 1));
    println!("CU withdraw (whole tx): {}", out.cu);
}

#[test]
fn req_141_change_note_spendable_and_zero_change() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let change = w.withdrawn(&mut p, &note, &WSpec { w: u(400), ..Default::default() });
    assert_eq!(change.shares, u(600));
    let v = w.value(&p);
    let s = w.pool_state(&p).total_shares;
    let rcp0 = w.usdc_of(Who::Rcp);
    let zero = w.withdrawn(&mut p, &change, &WSpec { w: u(600), change_tag: 2, ..Default::default() });
    assert_eq!(zero.shares, 0);
    assert_eq!(w.usdc_of(Who::Rcp) - rcp0, ((u(600) as u128 * v as u128) / s as u128) as u64);
    assert_eq!(w.tree_state(&p).next_index, 3, "0-share change note inserted");
    assert_eq!(w.chain_root(&p), p.notes.root());
    assert_eq!(w.pool_state(&p).total_shares, 0);
}

#[test]
fn req_142_double_spend_refused() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    w.withdrawn(&mut p, &note, &WSpec { w: u(100), ..Default::default() });
    let s = w.pool_state(&p);
    let vault = w.vault_bal(&p);
    let again = w.make_withdraw(&p, &note, &WSpec { w: u(200), change_tag: 2, ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &again, Who::Rel), 0);
    let s2 = w.pool_state(&p);
    assert_eq!((s.total_shares, s.idle_usdc, vault), (s2.total_shares, s2.idle_usdc, w.vault_bal(&p)));
}

#[test]
fn req_143_root_must_be_recent() {
    // 29 newer roots: still accepted.
    let mut w = World::new();
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(1_000));
    for _ in 0..29 {
        w.deposited(&mut p, Who::Inv2, 1);
    }
    let ok = w.make_withdraw(&p, &note, &WSpec { w: u(10), root_at: Some(1), ..Default::default() });
    w.send_withdraw(&mut p, &ok, Who::Rel).expect("root 29 inserts old");

    // 30 newer roots: evicted.
    let mut w = World::new();
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(1_000));
    for _ in 0..30 {
        w.deposited(&mut p, Who::Inv2, 1);
    }
    let old = w.make_withdraw(&p, &note, &WSpec { w: u(10), root_at: Some(1), ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &old, Who::Rel), 6019);
    let mut x = old.clone();
    x.root = secret("random root", 1);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6019);
    let mut q2 = w.q2();
    w.deposited(&mut q2, Who::Inv, u(5));
    let mut x = old.clone();
    x.root = w.chain_root(&q2);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6019);
}

#[test]
fn req_144_amount_checks() {
    let mut w = World::new();
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(1_000));
    let a = w.drawn(&p, &DrawSpec { amount: u(600), ..Default::default() });
    // V = S = 1,000; idle 400.
    let x = w.make_withdraw(&p, &note, &WSpec { w: 0, change_tag: 1, ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6004);
    let x = w.make_withdraw(&p, &note, &WSpec { w: u(500), change_tag: 2, ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6018);
    let x = w.make_withdraw(&p, &note, &WSpec { w: u(1), fee: u(1) + 1, change_tag: 3, ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6025);
    // Write off the 600: V = 400, S = 1,000.
    let due = w.loan_state(&p.key, &a.loan_commitment).due_at;
    w.set_time(due + 1);
    w.write_off(&p, &a.loan_commitment, Who::Adm).unwrap();
    let x = w.make_withdraw(&p, &note, &WSpec { w: 2, change_tag: 4, ..Default::default() });
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6024);
    let rcp0 = w.usdc_of(Who::Rcp);
    let x = w.make_withdraw(&p, &note, &WSpec { w: 3, change_tag: 5, ..Default::default() });
    w.send_withdraw(&mut p, &x, Who::Rel).expect("payout 1 base unit");
    assert_eq!(w.usdc_of(Who::Rcp) - rcp0, 1);
}

#[test]
fn req_145_proof_bound_to_the_withdraw() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(100), fee: u(1), ..Default::default() });
    let cases: Vec<(&str, Box<dyn Fn(&mut WArgs, &World)>)> = vec![
        ("recipient", Box::new(|x, w| x.recipient_usdc = w.usdc_ata(Who::Rcp2))),
        ("fee account", Box::new(|x, w| x.fee_usdc = w.usdc_ata(Who::X))),
        ("fee", Box::new(|x, _| x.fee += 1)),
        ("withdraw shares", Box::new(|x, _| x.w += 1)),
        ("change commitment", Box::new(|x, _| x.change_commitment = secret("other change", 1))),
        ("nullifier hash", Box::new(|x, _| x.nullifier_hash = secret("other nullifier", 1))),
    ];
    for (name, f) in cases {
        let mut x = a.clone();
        f(&mut x, &w);
        let r = w.send_withdraw(&mut p, &x, Who::Rel);
        assert!(r.as_ref().err().map(|e| e.contains("Custom(6017)")).unwrap_or(false), "{name}: {r:?}");
    }
    // Proof for Q1 sent to Q2, with Q1's root copied into Q2's history.
    let mut q2 = w.q2();
    w.deposited(&mut q2, Who::Inv, u(5_000));
    let mut t = w.tree_state(&q2);
    t.roots[0] = a.root;
    w.set_tree_state(&q2, &t);
    let r = w.send(w.withdraw_ixs(&q2, &a, Who::Rel), Who::Rel);
    assert_err(r, 6017);
    w.send_withdraw(&mut p, &a, Who::Rel).expect("exactly this withdraw");
}

#[test]
fn req_146_field_elements_below_r() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(100), ..Default::default() });
    let mut x = a.clone();
    x.nullifier_hash = add_be(&a.nullifier_hash, &R);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6011);
    let mut x = a.clone();
    x.root = add_be(&a.root, &R);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6011);
    let mut x = a.clone();
    x.change_commitment = add_be(&a.change_commitment, &R);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6011);
    w.send_withdraw(&mut p, &a, Who::Rel).expect("below r");
}

#[test]
fn req_147_any_submitter_payout_mint_checked() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let n2 = w.deposited(&mut p, Who::Inv2, u(100));
    let other = w.other_mint();
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(100), ..Default::default() });
    let mut x = a.clone();
    x.recipient_usdc = get_associated_token_address(&w.key(Who::Rcp), &other);
    assert_err(w.send_withdraw(&mut p, &x, Who::Rel), 6027);
    w.send_withdraw(&mut p, &a, Who::Rel).expect("relayer submits");
    w.fund(Who::Rcp2, 1_000_000_000, 0);
    let b = w.make_withdraw(&p, &n2, &WSpec { w: u(50), recipient: Who::Rcp2, fee_to: Who::Rcp2, change_tag: 2, ..Default::default() });
    w.send_withdraw(&mut p, &b, Who::Rcp2).expect("a fresh wallet submits");
}

#[test]
fn req_148_withdraw_more_than_total_shares_refused() {
    let mut w = World::new();
    let (mut p, note) = pool_s1000_v1100(&mut w);
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(400), ..Default::default() });
    let mut s = w.pool_state(&p);
    s.total_shares = u(400) - 1;
    w.set_pool_state(&p, &s);
    assert_err(w.send_withdraw(&mut p, &a, Who::Rel), 6031);
    s.total_shares = u(400);
    w.set_pool_state(&p, &s);
    w.send_withdraw(&mut p, &a, Who::Rel).expect("w <= S");
}
