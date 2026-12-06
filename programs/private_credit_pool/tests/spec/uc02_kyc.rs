//! UC-02 Set the KYC allowlist root (IX-102).
use crate::common::*;

#[test]
fn req_106_admin_sets_kyc_root() {
    let mut w = World::new();
    let p = w.create_bare(Who::Adm, 1, 6_000);
    let (r1, r2) = (secret("root", 1), secret("root", 2));
    w.set_kyc_root(&p, Who::Adm, r1).unwrap();
    assert_eq!(w.pool_state(&p).kyc_root, r1);
    w.set_kyc_root(&p, Who::Adm, r2).unwrap();
    assert_eq!(w.pool_state(&p).kyc_root, r2);
    assert_err(w.set_kyc_root(&p, Who::X, r1), 6007);
    assert_eq!(w.pool_state(&p).kyc_root, r2);
}

#[test]
fn req_107_kyc_root_must_be_nonzero_field_element() {
    let mut w = World::new();
    let p = w.create_bare(Who::Adm, 1, 6_000);
    let r_minus_1 = {
        let mut x = R;
        x[31] -= 1;
        x
    };
    w.set_kyc_root(&p, Who::Adm, r_minus_1).expect("r - 1 is valid");
    assert_err(w.set_kyc_root(&p, Who::Adm, R), 6011);
    assert_err(w.set_kyc_root(&p, Who::Adm, [0xff; 32]), 6011);
    assert_err(w.set_kyc_root(&p, Who::Adm, [0u8; 32]), 6011);
    assert_eq!(w.pool_state(&p).kyc_root, r_minus_1);
}

#[test]
fn req_108_replaced_root_no_longer_works() {
    let mut w = World::new();
    let mut p = w.q1();
    w.deposited(&mut p, Who::Inv, u(20_000));
    let old = w.make_draw(&p, &DrawSpec::default());
    // New list adds a third borrower: new root R2.
    let k3 = secret("kyc", 3);
    p.kyc_secrets.push(k3);
    p.kyc.leaves.push(h(&[k3]));
    let r2 = p.kyc.root();
    w.set_kyc_root(&p, Who::Adm, r2).unwrap();
    assert_err(w.send_draw(&p, &old), 6017);
    let fresh = w.make_draw(&p, &DrawSpec { salt: 2, ..Default::default() });
    w.send_draw(&p, &fresh).expect("proof against R2");
}
