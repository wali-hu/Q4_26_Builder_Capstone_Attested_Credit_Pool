//! UC-03 Register a collateral attestor (IX-103).
use crate::common::*;

#[test]
fn req_109_admin_sets_attestor() {
    let mut w = World::new();
    let p = w.q1();
    assert_eq!(w.pool_state(&p).attestor, w.key(Who::Att));
    let t2 = w.key(Who::Att2);
    assert_err(w.set_attestor(&p, Who::X, t2), 6007);
    assert_eq!(w.pool_state(&p).attestor, w.key(Who::Att));
    w.set_attestor(&p, Who::Adm, t2).unwrap();
    assert_eq!(w.pool_state(&p).attestor, t2);
}

#[test]
fn req_110_attestor_cannot_be_admin_relayer_or_default() {
    let mut w = World::new();
    let p = w.create_bare(Who::Adm, 1, 6_000);
    for bad in [w.key(Who::Adm), w.key(Who::Rel), Pubkey::default()] {
        assert_err(w.set_attestor(&p, Who::Adm, bad), 6003);
    }
    let t = w.key(Who::Att);
    w.set_attestor(&p, Who::Adm, t).expect("T is valid");
}

#[test]
fn req_111_old_attestor_refused_after_rotation() {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(20_000));
    let t2 = w.key(Who::Att2);
    w.set_attestor(&p, Who::Adm, t2).unwrap();
    let old = w.make_draw(&p, &DrawSpec { signer: Some(Who::Att), ..Default::default() });
    assert_err(w.send_draw(&p, &old), 6013);
    let new = w.make_draw(&p, &DrawSpec { salt: 2, signer: Some(Who::Att2), ..Default::default() });
    w.send_draw(&p, &new).expect("signed by T2");
}
