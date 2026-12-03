//! Privacy claims REQ-170 to REQ-175: what an observer of transactions, logs and accounts can and
//! cannot learn (docs/SPEC-v2.md section 6).
use crate::common::*;

/// Byte strings that identify the borrower or its hidden terms.
fn borrower_secrets(w: &World, a: &DrawArgs) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("borrower wallet", w.key(Who::Bor1).to_bytes().to_vec()),
        ("borrowerId", a.borrower_id.to_vec()),
        ("kyc secret k", a.k.to_vec()),
        ("collateral u64 LE", a.collateral.to_le_bytes().to_vec()),
        ("collateral u64 BE", a.collateral.to_be_bytes().to_vec()),
        ("collateral field", fe(a.collateral).to_vec()),
        ("rate field", fe(a.rate_bps as u64).to_vec()),
        ("attSalt", a.att_salt.to_vec()),
        ("loanSalt", a.loan_salt.to_vec()),
    ]
}

fn scan(label: &str, hay: &[u8], secrets: &[(&'static str, Vec<u8>)]) {
    for (name, s) in secrets {
        assert!(!contains(hay, s), "{label}: observer can read {name}");
    }
}

fn observable(w: &World, out: &Out, ixs: &[anchor_lang::solana_program::instruction::Instruction]) -> Vec<u8> {
    let mut hay = out.tx.clone();
    hay.extend(out.logs.join("\n").as_bytes());
    for l in &out.logs {
        if let Some(b64) = l.strip_prefix("Program data: ") {
            use base64::Engine;
            hay.extend(base64::engine::general_purpose::STANDARD.decode(b64).unwrap());
        }
    }
    hay.extend(w.writable_data(ixs));
    hay
}

fn draw_world() -> (World, PoolRef, DrawArgs, Out, Vec<anchor_lang::solana_program::instruction::Instruction>) {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(20_000));
    let a = w.make_draw(&p, &DrawSpec { collateral: u(12_345), amount: u(6_000), rate_bps: 917, ..Default::default() });
    let ixs = w.draw_ixs(&p, &a);
    let out = w.send(ixs.clone(), Who::Rel).expect("draw");
    (w, p, a, out, ixs)
}

#[test]
fn req_170_observer_cannot_learn_who_borrowed() {
    let (w, _p, a, out, ixs) = draw_world();
    let hay = observable(&w, &out, &ixs);
    scan("draw", &hay, &borrower_secrets(&w, &a));
    // Only signer: the relayer. Recipient: a fresh address with no SOL and no history.
    assert_eq!(out.tx[0], 1, "one signature");
    let signer_bytes = &out.tx[1 + 64 + 3 + 1..1 + 64 + 3 + 1 + 32];
    assert_eq!(signer_bytes, w.key(Who::Rel).as_ref());
    assert_eq!(w.svm.get_balance(&w.key(Who::A1)).unwrap_or(0), 0, "payout owner is fresh");
}

#[test]
fn req_171_observer_cannot_learn_collateral_or_ltv() {
    let (w, p, a, out, ixs) = draw_world();
    // The Ed25519 instruction is part of the tx bytes scanned here.
    scan("draw incl. Ed25519", &observable(&w, &out, &ixs), &borrower_secrets(&w, &a));
    let ev = events::<LoanDrawn>(&out.logs);
    assert_eq!((ev[0].loan_commitment, ev[0].amount), (a.loan_commitment, u(6_000)));
    let l = w.loan_state(&p.key, &a.loan_commitment);
    let raw = w.data(&w.loan_pda(&p.key, &a.loan_commitment));
    scan("loan record", &raw, &borrower_secrets(&w, &a));
    assert_eq!(l.principal, u(6_000));
}

#[test]
fn req_172_withdraw_not_linked_to_deposit() {
    let mut w = World::new();
    let mut p = w.q1();
    let note = w.deposited(&mut p, Who::Inv, u(1_000));
    let other = w.deposited(&mut p, Who::Inv2, u(1_000));
    let nh = note.nullifier_hash();
    // Before the withdraw the nullifier hash is nowhere on chain.
    for acc in [p.key, p.tree] {
        assert!(!contains(&w.data(&acc), &nh));
    }
    // Default path: through the relayer, with a fee.
    let a = w.make_withdraw(&p, &note, &WSpec { w: u(300), fee: u(1), ..Default::default() });
    let ixs = w.withdraw_ixs(&p, &a, Who::Rel);
    let (_, out) = w.send_withdraw(&mut p, &a, Who::Rel).expect("withdraw");
    let hay = observable(&w, &out, &ixs);
    let secrets = vec![
        ("spent commitment", note.commitment.to_vec()),
        ("inner", note.inner.to_vec()),
        ("n", note.n.to_vec()),
        ("r", note.r.to_vec()),
        ("depositor wallet", w.key(Who::Inv).to_bytes().to_vec()),
    ];
    scan("withdraw", &hay, &secrets);
    // A withdraw of the other note has the same shape.
    let b = w.make_withdraw(&p, &other, &WSpec { w: u(500), fee: u(1), change_tag: 2, ..Default::default() });
    let ixs2 = w.withdraw_ixs(&p, &b, Who::Rel);
    for (x, y) in ixs.iter().zip(ixs2.iter()) {
        assert_eq!(x.program_id, y.program_id);
        assert_eq!(x.data.len(), y.data.len(), "same instruction layout");
        let fx: Vec<(bool, bool)> = x.accounts.iter().map(|m| (m.is_signer, m.is_writable)).collect();
        let fy: Vec<(bool, bool)> = y.accounts.iter().map(|m| (m.is_signer, m.is_writable)).collect();
        assert_eq!(fx, fy, "same account list shape");
    }
}

#[test]
fn req_173_totals_and_edges_visible() {
    let mut w = World::new();
    let mut p = w.q1();
    let ix = w.ix_deposit(&p, Who::Inv, u(1_000), secret("i", 1), vec![]);
    let dep = w.send_ix(ix, Who::Inv).unwrap();
    assert!(contains(&dep.tx, w.key(Who::Inv).as_ref()), "depositor wallet visible");
    assert!(contains(&dep.tx, &u(1_000).to_le_bytes()), "deposit amount visible");
    let c = events::<NoteCreated>(&dep.logs)[0].commitment;
    p.notes.leaves.push(c);
    let a = w.make_draw(&p, &DrawSpec { amount: u(500), ..Default::default() });
    let out = w.send_draw(&p, &a).unwrap();
    assert_eq!(events::<LoanDrawn>(&out.logs)[0].amount, u(500), "draw amount visible");
    assert!(contains(&out.tx, a.recipient_usdc.as_ref()), "draw recipient visible");
    let ix = w.ix_repay(&p.key, w.loan_pda(&p.key, &a.loan_commitment), Who::Inv2, u(550));
    let rep = w.send_ix(ix, Who::Inv2).unwrap();
    assert!(contains(&rep.tx, w.key(Who::Inv2).as_ref()) && contains(&rep.tx, &u(550).to_le_bytes()), "repay payer and amount visible");
    let s = w.pool_state(&p);
    assert_eq!((s.idle_usdc, s.total_outstanding, s.total_shares), (u(1_050), 0, u(1_000)), "totals readable");
}

#[test]
fn req_174_auditor_sees_everything_others_nothing() {
    let mut w = World::new();
    let mut p = w.q1();
    let vp = p.viewing_pub;
    // Two deposits with real encrypted notes (first deposits: shares = amount).
    let mut notes = vec![];
    for (who, amt, label) in [(Who::Inv, u(1_000), "inv-1"), (Who::Inv2, u(500), "inv-2")] {
        let i = w.next();
        let (n, r) = (secret("n", i), secret("r", i));
        let inner = h(&[n, r]);
        let blob = encrypt_note(&vp, &serde_json::json!({
            "kind": "investor", "shares": amt.to_string(), "inner": hex(&inner),
            "nullifierHash": hex(&h(&[n])), "label": label }));
        let ix = w.ix_deposit(&p, who, amt, inner, blob);
        w.send_ix(ix, who).unwrap();
        let commitment = h(&[fe(amt), inner]);
        let leaf_index = p.notes.leaves.len() as u32;
        p.notes.leaves.push(commitment);
        notes.push(Note { pool: p.key, shares: amt, n, r, inner, commitment, leaf_index });
    }
    // Loan 1 with a posted note, loan 2 without.
    let l1 = w.drawn(&p, &DrawSpec { amount: u(600), collateral: u(2_000), rate_bps: 900, ..Default::default() });
    let blob = encrypt_note(&vp, &serde_json::json!({
        "kind": "loan", "borrowerId": hex(&l1.borrower_id), "collateralValue": l1.collateral.to_string(),
        "rateBps": l1.rate_bps, "attSalt": hex(&l1.att_salt), "loanSalt": hex(&l1.loan_salt),
        "amount": l1.amount.to_string(), "label": "sme-1" }));
    let ix = w.ix_post_note(&p, Who::Rel, &l1.loan_commitment, blob);
    w.send_ix(ix, Who::Rel).unwrap();
    let l2 = w.drawn(&p, &DrawSpec { amount: u(300), salt: 2, recipient: Who::A2, ..Default::default() });
    // Partial withdraw of note 0 through the relayer, with an encrypted change note.
    let mut a = w.make_withdraw(&p, &notes[0], &WSpec { w: u(200), ..Default::default() });
    a.encrypted_note = encrypt_note(&vp, &serde_json::json!({
        "kind": "investor", "shares": u(800).to_string(), "inner": hex(&a.change.inner),
        "nullifierHash": hex(&h(&[a.change.n])), "label": "inv-1-change" }));
    w.send_withdraw(&mut p, &a, Who::Rel).unwrap();
    // Grant: viewing secret encrypted to the auditor's x25519 key.
    let aud_x = x25519_pub(&auditor_secret(1));
    let grant_blob = encrypt_note(&aud_x, &serde_json::json!({ "viewingSecret": hex(&viewing_secret()) }));
    let ix = w.ix_grant(&p, Who::Adm, w.key(Who::Aud), aud_x, grant_blob.clone());
    w.send_ix(ix, Who::Adm).unwrap();

    // Everything an observer (and the auditor) can read from chain, as the auditor script gets it.
    let s = w.pool_state(&p);
    let loans: Vec<serde_json::Value> = [&l1, &l2].iter().map(|l| {
        let st = w.loan_state(&p.key, &l.loan_commitment);
        serde_json::json!({ "commitment": hex(&l.loan_commitment), "principal": st.principal.to_string(),
            "status": format!("{:?}", st.status), "notePosted": st.note_posted })
    }).collect();
    let dump = |auditor_secret: [u8; 32]| serde_json::json!({
        "programId": w.pid.to_string(), "pool": p.key.to_string(), "maxLtvBps": s.max_ltv_bps,
        "totalShares": s.total_shares.to_string(), "totalOutstanding": s.total_outstanding.to_string(),
        "grantBlob": hex(&grant_blob), "auditorSecret": hex(&auditor_secret),
        "logs": w.history.concat(), "loans": loans,
        "attestationAccounts": [hex(w.att_pda(&p.key, &l1.att_commitment).as_ref()), hex(w.att_pda(&p.key, &l2.att_commitment).as_ref())],
    });
    let report: serde_json::Value =
        serde_json::from_str(&node("zk/scripts/audit-core.mjs", &[], &dump(auditor_secret(1)).to_string())).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(report["sumUnspentShares"], s.total_shares.to_string());
    assert_eq!(report["sumOutstanding"], s.total_outstanding.to_string());
    assert_eq!(report["notes"].as_array().unwrap().len(), 3);
    assert_eq!(report["loans"][0]["ltvBps"], 3_000);
    assert_eq!(report["flags"][0]["loan"], hex(&l2.loan_commitment));
    assert_eq!(report["flags"][0]["reason"], "note_posted=false");
    // A wrong key opens nothing.
    let bad: serde_json::Value =
        serde_json::from_str(&node("zk/scripts/audit-core.mjs", &[], &dump(auditor_secret(2)).to_string())).unwrap();
    assert_eq!(bad["ok"], false);
    assert!(bad["errors"][0].as_str().unwrap().contains("viewing key"), "{bad}");
}

#[test]
fn req_175_repay_does_not_reveal_borrower() {
    let (mut w, p, a, _, _) = draw_world();
    // Repay from the payout address A1 (gets SOL for the fee from the fund).
    w.fund(Who::A1, 1_000_000_000, u(100));
    let b = w.drawn(&p, &DrawSpec { amount: u(1_000), salt: 2, recipient: Who::A2, ..Default::default() });
    let ix1 = w.ix_repay(&p.key, w.loan_pda(&p.key, &a.loan_commitment), Who::A1, u(6_100));
    let out1 = w.send(vec![ix1.clone()], Who::A1).expect("repay by A1");
    scan("repay by A1", &observable(&w, &out1, &[ix1]), &borrower_secrets(&w, &a));
    // Repay submitted by the relayer from its own USDC.
    let ix2 = w.ix_repay(&p.key, w.loan_pda(&p.key, &b.loan_commitment), Who::Rel, u(1_050));
    let out2 = w.send(vec![ix2.clone()], Who::Rel).expect("repay by relayer");
    scan("repay by relayer", &observable(&w, &out2, &[ix2]), &borrower_secrets(&w, &b));
}
