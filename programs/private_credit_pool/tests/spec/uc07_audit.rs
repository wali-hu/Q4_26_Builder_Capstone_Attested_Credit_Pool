//! UC-07 Grant auditor access (IX-109) and UC-08 Record an audit attestation (IX-110).
use crate::common::*;

#[test]
fn req_138_admin_records_grant_with_time() {
    let mut w = World::new();
    let p = w.q1();
    let aud = w.key(Who::Aud);
    let x = x25519_pub(&auditor_secret(1));
    let blob = vec![0x42u8; 104];
    let ix = w.ix_grant(&p, Who::X, aud, x, blob.clone());
    assert_err(w.send_ix(ix, Who::X), 6007);
    let ix = w.ix_grant(&p, Who::Adm, aud, x, vec![0; MAX_VIEWING_KEY_BLOB + 1]);
    assert_err(w.send_ix(ix, Who::Adm), 6028);
    let now = w.now();
    let ix = w.ix_grant(&p, Who::Adm, aud, x, blob.clone());
    let out = w.send_ix(ix, Who::Adm).expect("admin grants");
    let g: AuditorGrant = w.account(&w.grant_pda(&p.key, &aud));
    assert_eq!((g.pool, g.auditor, g.auditor_x25519, g.encrypted_viewing_key.clone(), g.granted_at), (p.key, aud, x, blob.clone(), now));
    let ev = events::<AuditorGranted>(&out.logs);
    assert_eq!((ev[0].pool, ev[0].auditor, ev[0].granted_at), (p.key, aud, now));
    let ix = w.ix_grant(&p, Who::Adm, aud, x, blob);
    assert_err(w.send_ix(ix, Who::Adm), 0);
}

#[test]
fn req_139_granted_auditor_records_audit() {
    let mut w = World::new();
    let mut p = w.q1();
    let q2 = w.q2();
    w.deposited(&mut p, Who::Inv, u(1_000));
    let aud = w.key(Who::Aud);
    let ix = w.ix_grant(&p, Who::Adm, aud, x25519_pub(&auditor_secret(1)), vec![1; 104]);
    w.send_ix(ix, Who::Adm).unwrap();
    let grant = w.grant_pda(&p.key, &aud);

    // No grant: X passes its (missing) grant address.
    let ix = w.ix_audit(&p, Who::X, w.grant_pda(&p.key, &w.key(Who::X)), [7; 32]);
    assert_err(w.send_ix(ix, Who::X), 6033);
    // X passes U's grant.
    let ix = w.ix_audit(&p, Who::X, grant, [7; 32]);
    assert_err(w.send_ix(ix, Who::X), 6033);
    // U's Q1 grant used for Q2.
    let ix = w.ix_audit(&q2, Who::Aud, grant, [7; 32]);
    assert_err(w.send_ix(ix, Who::Aud), 6033);

    let now = w.now();
    let ix = w.ix_audit(&p, Who::Aud, grant, [7; 32]);
    w.send_ix(ix, Who::Aud).expect("granted auditor");
    let r: AuditRecord = w.account(&w.audit_pda(&p.key, 0));
    let s = w.pool_state(&p);
    assert_eq!((r.pool, r.auditor, r.index, r.report_hash), (p.key, aud, 0, [7; 32]));
    assert_eq!((r.idle_usdc, r.total_outstanding, r.total_shares, r.next_index), (s.idle_usdc, s.total_outstanding, s.total_shares, 1));
    assert_eq!(r.audited_at, now);
    assert_eq!(s.audit_count, 1);
    w.warp(DAY);
    let ix = w.ix_audit(&p, Who::Aud, grant, [8; 32]);
    w.send_ix(ix, Who::Aud).expect("second audit");
    let r1: AuditRecord = w.account(&w.audit_pda(&p.key, 1));
    assert_eq!((r1.index, r1.report_hash), (1, [8; 32]));
    assert_eq!(w.pool_state(&p).audit_count, 2);
}
