//! UC-05 Draw a private loan (IX-105 draw_loan, IX-106 post_loan_note).
use crate::common::*;
use anchor_lang::solana_program::instruction::Instruction;

/// Q1 with 20,000 deposited.
fn funded(w: &mut World) -> PoolRef {
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(20_000));
    p
}

/// Raw Ed25519 precompile instruction: header (count, pad), offset records, body.
fn ed_raw(count: u8, records: &[[u16; 7]], body: &[u8]) -> Instruction {
    let mut d = vec![count, 0];
    for r in records {
        for v in r {
            d.extend_from_slice(&v.to_le_bytes());
        }
    }
    d.extend_from_slice(body);
    Instruction { program_id: ED25519_ID, accounts: vec![], data: d }
}

const M: u16 = u16::MAX;

#[test]
fn req_119_valid_draw_pays_and_records() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.make_draw(&p, &DrawSpec::default());
    let now = w.now();
    let out = w.send_draw(&p, &a).expect("valid draw");
    assert_eq!(w.usdc_of(Who::A1), u(6_000));
    let s = w.pool_state(&p);
    assert_eq!((s.idle_usdc, s.total_outstanding), (u(14_000), u(6_000)));
    let l = w.loan_state(&p.key, &a.loan_commitment);
    assert_eq!(l.pool, p.key);
    assert_eq!(l.commitment, a.loan_commitment);
    assert_eq!(l.principal, u(6_000));
    assert_eq!((l.drawn_at, l.due_at), (now, now + 90 * DAY));
    assert_eq!(l.status, LoanStatus::Drawn);
    assert!(!l.note_posted);
    let att: AttestationRecord = w.account(&w.att_pda(&p.key, &a.att_commitment));
    assert_eq!((att.pool, att.loan_commitment, att.used_at), (p.key, a.loan_commitment, now));
    let ev = events::<LoanDrawn>(&out.logs);
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].pool, ev[0].loan_commitment, ev[0].amount, ev[0].due_at), (p.key, a.loan_commitment, u(6_000), now + 90 * DAY));
    println!("CU draw_loan (whole tx): {}", out.cu);
}

#[test]
fn req_120_only_relayer_submits() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.make_draw(&p, &DrawSpec::default());
    for who in [Who::Bor1, Who::Adm, Who::X] {
        let ixs = vec![World::cu_ix(400_000), w.ed_ix(a.signer, &a.msg), w.ix_draw(&p, &a, w.key(who))];
        assert_err(w.send(ixs, who), 6008);
    }
    assert_eq!(w.usdc_of(Who::A1), 0);
    w.send_draw(&p, &a).expect("relayer");
}

#[test]
fn req_121_draw_before_setup_refused() {
    let mut w = World::new();
    let full = funded(&mut w);
    let mut bare = w.create_bare(Who::Adm, 7, 6_000);
    w.deposited(&mut bare, Who::Inv, u(20_000));
    // Args (and proof) from the configured pool, message re-made for the bare pool.
    let mut a = w.make_draw(&full, &DrawSpec::default());
    a.msg = World::att_msg(&bare.key, &a.att_commitment, w.now());
    assert_err(w.send_draw(&bare, &a), 6009);
    let root = bare.kyc.root();
    w.set_kyc_root(&bare, Who::Adm, root).unwrap();
    assert_err(w.send_draw(&bare, &a), 6010);
    let t = w.key(Who::Att);
    w.set_attestor(&bare, Who::Adm, t).unwrap();
    let ok = w.make_draw(&bare, &DrawSpec { salt: 2, ..Default::default() });
    w.send_draw(&bare, &ok).expect("after IX-102 and IX-103");
}

#[test]
fn req_122_amount_checks() {
    let mut w = World::new();
    let p = funded(&mut w);
    let zero = w.make_draw(&p, &DrawSpec { amount: 0, salt: 2, ..Default::default() });
    assert_err(w.send_draw(&p, &zero), 6004);
    let over = w.make_draw(&p, &DrawSpec { amount: u(20_000) + 1, collateral: u(40_000), salt: 3, ..Default::default() });
    assert_err(w.send_draw(&p, &over), 6018);
    let all = w.make_draw(&p, &DrawSpec { amount: u(20_000), collateral: u(40_000), salt: 4, ..Default::default() });
    w.send_draw(&p, &all).expect("amount = idle");
    assert_eq!(w.pool_state(&p).idle_usdc, 0);
}

#[test]
fn req_123_ed25519_must_be_right_before() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.make_draw(&p, &DrawSpec::default());
    let rel = w.key(Who::Rel);
    // No Ed25519 instruction, draw first.
    assert_err(w.send(vec![w.ix_draw(&p, &a, rel)], Who::Rel), 6023);
    // Something else right before, no Ed25519 at all.
    assert_err(w.send(vec![World::cu_ix(400_000), w.ix_draw(&p, &a, rel)], Who::Rel), 6023);
    // Ed25519 at index 0, another instruction between.
    let ixs = vec![w.ed_ix(a.signer, &a.msg), World::cu_ix(400_000), w.ix_draw(&p, &a, rel)];
    assert_err(w.send(ixs, Who::Rel), 6023);
    w.send_draw(&p, &a).expect("standard layout");
}

#[test]
fn req_124_ed25519_layout_fixed_offset_spoofing() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.make_draw(&p, &DrawSpec::default());
    let rel = w.key(Who::Rel);
    let (t, x) = (w.kp(Who::Att), w.kp(Who::X));
    let msg = a.msg.clone();
    let draw = w.ix_draw(&p, &a, rel);
    let body = |pk: &Keypair, m: &[u8], key_bytes: &[u8]| -> Vec<u8> {
        let mut b = key_bytes.to_vec();
        b.extend_from_slice(pk.sign_message(m).as_ref());
        b.extend_from_slice(m);
        b
    };

    // Two signatures (both valid, same data): header 2 + 2 x 14 = 30, key at 30, sig at 62, msg at 126.
    let b2 = body(&t, &msg, t.pubkey().as_ref());
    let r = [62u16, M, 30, M, 126, msg.len() as u16, M];
    let two = ed_raw(2, &[r, r], &b2);
    assert_err(w.send(vec![World::cu_ix(400_000), two, draw.clone()], Who::Rel), 6012);

    // Public key read from another instruction: X signs, T's key sits at offset 16 of the
    // checked instruction. The precompile accepts it (it checks X's key from instruction 0).
    let ed_x = w.ed_ix(Who::X, &msg);
    let spoof_pk = ed_raw(1, &[[48, M, 16, 0, 112, msg.len() as u16, M]], &body(&x, &msg, t.pubkey().as_ref()));
    assert_err(w.send(vec![ed_x, spoof_pk, draw.clone()], Who::Rel), 6012);

    // Message read from another instruction: T signed some other message.
    let mut other = msg.clone();
    other[79] ^= 0xff;
    let ed_other = w.ed_ix(Who::Att, &other);
    let mut b = t.pubkey().as_ref().to_vec();
    b.extend_from_slice(t.sign_message(&other).as_ref());
    b.extend_from_slice(&msg);
    let spoof_msg = ed_raw(1, &[[48, M, 16, M, 112, msg.len() as u16, 0]], &b);
    assert_err(w.send(vec![ed_other, spoof_msg, draw.clone()], Who::Rel), 6012);

    // Signature read from another instruction.
    let ed_t = w.ed_ix(Who::Att, &msg);
    let spoof_sig = ed_raw(1, &[[48, 0, 16, M, 112, msg.len() as u16, M]], &body(&x, &msg, t.pubkey().as_ref()));
    assert_err(w.send(vec![ed_t, spoof_sig, draw.clone()], Who::Rel), 6012);

    // Offsets moved: one padding byte before the message (a valid precompile instruction).
    let mut bm = t.pubkey().as_ref().to_vec();
    bm.extend_from_slice(t.sign_message(&msg).as_ref());
    bm.push(0);
    bm.extend_from_slice(&msg);
    let moved = ed_raw(1, &[[48, M, 16, M, 113, msg.len() as u16, M]], &bm);
    assert_err(w.send(vec![World::cu_ix(400_000), moved, draw.clone()], Who::Rel), 6012);

    // Message length 79 and 81.
    let short = w.ed_ix(Who::Att, &msg[..79]);
    assert_err(w.send(vec![World::cu_ix(400_000), short, draw.clone()], Who::Rel), 6012);
    let mut long_msg = msg.clone();
    long_msg.push(0);
    let long = w.ed_ix(Who::Att, &long_msg);
    assert_err(w.send(vec![World::cu_ix(400_000), long, draw.clone()], Who::Rel), 6012);

    w.send_draw(&p, &a).expect("standard layout still works");
}

#[test]
fn req_125_signer_must_be_pool_attestor() {
    let mut w = World::new();
    let p = funded(&mut w);
    let mut a = w.make_draw(&p, &DrawSpec::default());
    for who in [Who::X, Who::Adm, Who::Rel, Who::Bor1] {
        a.signer = who;
        assert_err(w.send_draw(&p, &a), 6013);
    }
    a.signer = Who::Att;
    w.send_draw(&p, &a).expect("T");
}

#[test]
fn req_126_message_must_be_for_this_pool() {
    let mut w = World::new();
    let p = funded(&mut w);
    let q2 = w.q2();
    let mut a = w.make_draw(&p, &DrawSpec::default());
    let good = a.msg.clone();
    a.msg[0] ^= 1;
    assert_err(w.send_draw(&p, &a), 6014);
    a.msg = World::att_msg(&q2.key, &a.att_commitment, w.now());
    assert_err(w.send_draw(&p, &a), 6014);
    a.msg = good;
    w.send_draw(&p, &a).expect("domain ACPV2ATT, pool Q1");
}

#[test]
fn req_127_attestation_age() {
    let mut w = World::new();
    let p = funded(&mut w);
    let now = w.now();
    let mut a = w.make_draw(&p, &DrawSpec { amount: u(1_000), ..Default::default() });
    a.msg = World::att_msg(&p.key, &a.att_commitment, now - 30 * DAY - 1);
    assert_err(w.send_draw(&p, &a), 6015);
    a.msg = World::att_msg(&p.key, &a.att_commitment, now + 1);
    assert_err(w.send_draw(&p, &a), 6016);
    a.msg = World::att_msg(&p.key, &a.att_commitment, now);
    w.send_draw(&p, &a).expect("age 0");
    let old = w.make_draw(&p, &DrawSpec { amount: u(1_000), salt: 2, issued_at: Some(now - 30 * DAY), ..Default::default() });
    w.send_draw(&p, &old).expect("age exactly 30 days");
}

#[test]
fn req_128_attestation_used_once() {
    let mut w = World::new();
    let p = funded(&mut w);
    let first = w.drawn(&p, &DrawSpec { amount: u(1_000), ..Default::default() });
    let again = w.make_draw(&p, &DrawSpec { amount: u(1_000), att_salt: Some(1), loan_salt: Some(2), ..Default::default() });
    assert_eq!(again.att_commitment, first.att_commitment);
    assert_ne!(again.loan_commitment, first.loan_commitment);
    let before = w.loan_state(&p.key, &first.loan_commitment);
    assert_err(w.send_draw(&p, &again), 0);
    let after = w.loan_state(&p.key, &first.loan_commitment);
    assert_eq!((before.principal, before.status), (after.principal, after.status));
    assert_eq!(w.usdc_of(Who::A1), u(1_000));
}

#[test]
fn req_129_loan_commitment_used_once() {
    let mut w = World::new();
    let p = funded(&mut w);
    let first = w.drawn(&p, &DrawSpec { amount: u(1_000), ..Default::default() });
    let again = w.make_draw(&p, &DrawSpec { amount: u(1_000), att_salt: Some(2), loan_salt: Some(1), ..Default::default() });
    assert_eq!(again.loan_commitment, first.loan_commitment);
    assert_ne!(again.att_commitment, first.att_commitment);
    assert_err(w.send_draw(&p, &again), 0);
}

#[test]
fn req_130_proof_bound_to_the_draw() {
    let mut w = World::new();
    let p = funded(&mut w);
    let mut q2 = w.q2();
    w.deposited(&mut q2, Who::Inv, u(20_000));
    let a = w.make_draw(&p, &DrawSpec::default());

    let mut x = a.clone();
    x.amount += 1;
    assert_err(w.send_draw(&p, &x), 6017);

    let mut x = a.clone();
    x.recipient_usdc = w.usdc_ata(Who::X); // front-run to the attacker's account
    assert_err(w.send_draw(&p, &x), 6017);

    let mut x = a.clone();
    x.msg = World::att_msg(&q2.key, &x.att_commitment, w.now());
    assert_err(w.send_draw(&q2, &x), 6017);

    let mut x = a.clone();
    x.loan_commitment = secret("other loan", 1);
    assert_err(w.send_draw(&p, &x), 6017);

    let mut x = a.clone();
    x.att_commitment = secret("other att", 1);
    x.msg = World::att_msg(&p.key, &x.att_commitment, w.now());
    assert_err(w.send_draw(&p, &x), 6017);

    // Pool's max LTV changed after proving.
    let mut s = w.pool_state(&p);
    s.max_ltv_bps = 5_000;
    w.set_pool_state(&p, &s);
    assert_err(w.send_draw(&p, &a), 6017);
    s.max_ltv_bps = 6_000;
    w.set_pool_state(&p, &s);

    w.send_draw(&p, &a).expect("exactly this draw");
}

#[test]
fn req_131_field_elements_below_r() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.make_draw(&p, &DrawSpec::default());
    let mut x = a.clone();
    x.loan_commitment = add_be(&a.loan_commitment, &R);
    assert_err(w.send_draw(&p, &x), 6011);
    let mut x = a.clone();
    x.att_commitment = add_be(&a.att_commitment, &R);
    x.msg = World::att_msg(&p.key, &x.att_commitment, w.now());
    assert_err(w.send_draw(&p, &x), 6011);
    w.send_draw(&p, &a).expect("below r");
}

#[test]
fn req_132_payout_account_and_vault() {
    let mut w = World::new();
    let p = funded(&mut w);
    let mut q2 = w.q2();
    w.deposited(&mut q2, Who::Inv, u(20_000));
    let other = w.other_mint();
    let a = w.make_draw(&p, &DrawSpec::default());
    let mut x = a.clone();
    x.recipient_usdc = get_associated_token_address(&w.key(Who::A1), &other);
    assert_err(w.send_draw(&p, &x), 6027);
    let mut ix = w.ix_draw(&p, &a, w.key(Who::Rel));
    ix.accounts[5].pubkey = q2.vault; // vault slot
    let ixs = vec![World::cu_ix(400_000), w.ed_ix(a.signer, &a.msg), ix];
    assert_err(w.send(ixs, Who::Rel), 6026);
    w.send_draw(&p, &a).expect("A1's USDC account");
}

#[test]
fn req_133_relayer_posts_loan_note_once() {
    let mut w = World::new();
    let p = funded(&mut w);
    let a = w.drawn(&p, &DrawSpec::default());
    let ix = w.ix_post_note(&p, Who::X, &a.loan_commitment, vec![1; 32]);
    assert_err(w.send_ix(ix, Who::X), 6008);
    let ix = w.ix_post_note(&p, Who::Rel, &a.loan_commitment, vec![1; MAX_NOTE_LEN + 1]);
    assert_err(w.send_ix(ix, Who::Rel), 6028);
    let note = vec![3u8; MAX_NOTE_LEN];
    let ix = w.ix_post_note(&p, Who::Rel, &a.loan_commitment, note.clone());
    let out = w.send_ix(ix, Who::Rel).expect("relayer posts");
    let ev = events::<LoanNotePosted>(&out.logs);
    assert_eq!((ev[0].pool, ev[0].loan_commitment, ev[0].encrypted_note.clone()), (p.key, a.loan_commitment, note));
    assert!(w.loan_state(&p.key, &a.loan_commitment).note_posted);
    let ix = w.ix_post_note(&p, Who::Rel, &a.loan_commitment, vec![4; 16]);
    assert_err(w.send_ix(ix, Who::Rel), 6029);
}
