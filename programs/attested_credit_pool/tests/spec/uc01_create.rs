//! UC-01 Create a lending pool (IX-01 create_pool). docs/SPEC.md REQ-01 to 09, 52 to 57.
use crate::common::*;
use Who::*;

#[test]
fn req_01_create_pool_records_settings() {
    let mut w = World::new();
    let p = w.p1();
    let s = w.pool_state(&p);
    assert_eq!(s.pool_id, 1);
    assert_eq!(s.usdc_mint, w.usdc);
    assert_eq!(s.share_mint, p.share_mint);
    assert_eq!(s.attestor, w.key(Att));
    assert_eq!(s.committee_len, 3);
    assert_eq!(s.committee[0], w.key(MA));
    assert_eq!(s.committee[1], w.key(MB));
    assert_eq!(s.committee[2], w.key(MC));
    assert_eq!(s.committee[3], Pubkey::default());
    assert_eq!(s.committee[4], Pubkey::default());
    assert_eq!(s.threshold, 2);
    assert_eq!(s.max_ltv_bps, 6_000);
    assert_eq!(s.fee_bps, 200);
    assert_eq!(s.loan_term_secs, 90 * DAY);
    assert_eq!(s.max_attestation_age_secs, 30 * DAY);
    assert_eq!(s.idle_usdc, 0);
    assert_eq!(s.total_outstanding, 0);
    // share mint: 6 decimals, authority = pool PDA, nothing issued
    let m = w.mint_state(&p.share_mint);
    assert_eq!(m.decimals, 6);
    assert_eq!(m.supply, 0);
    assert_eq!(m.mint_authority.unwrap(), p.pool);
    // vault: ATA(pool, stablecoin), empty
    let v = w.token_state(&p.vault);
    assert_eq!(v.mint, w.usdc);
    assert_eq!(v.owner, p.pool);
    assert_eq!(v.amount, 0);
}

#[test]
fn req_02_signer_is_admin() {
    let mut w = World::new();
    let p = w.p1();
    assert_eq!(w.pool_state(&p).admin, w.key(Adm));
    assert_ne!(w.pool_state(&p).admin, w.key(Att));
}

#[test]
fn req_03_zero_threshold_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.threshold = 0;
    assert_err(w.create(Adm, &s), 6000);
    let p = w.pool_keys(Adm, 1, w.usdc);
    assert!(!w.exists(&p.pool), "no pool may exist after a refused create");
    s.threshold = 1;
    w.create(Adm, &s).unwrap();
    assert_eq!(w.pool_state(&p).threshold, 1);
}

#[test]
fn req_04_threshold_above_committee_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.threshold = 4;
    assert_err(w.create(Adm, &s), 6000);
    s.threshold = 3;
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_05_six_members_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.committee = (0..6).map(|_| Keypair::new().pubkey()).collect();
    assert_err(w.create(Adm, &s), 6001);
    s.committee.truncate(5);
    w.create(Adm, &s).unwrap();
    let p = w.pool_keys(Adm, 1, w.usdc);
    assert_eq!(w.pool_state(&p).committee_len, 5);
}

#[test]
fn req_06_duplicate_member_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.committee = vec![w.key(MA), w.key(MB), w.key(MA)];
    assert_err(w.create(Adm, &s), 6002);
    s.committee = vec![w.key(MA), w.key(MB), w.key(MC)];
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_07_ltv_above_10000_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.max_ltv_bps = 10_001;
    assert_err(w.create(Adm, &s), 6003);
    s.max_ltv_bps = 10_000;
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_08_fee_above_2000_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.fee_bps = 2_001;
    assert_err(w.create(Adm, &s), 6004);
    s.fee_bps = 2_000;
    w.create(Adm, &s).unwrap();
    s.pool_id = 2;
    s.fee_bps = 0;
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_09_duplicate_pool_id_refused() {
    let mut w = World::new();
    let p = w.p1();
    let before = w.data(&p.pool);
    let mut s = w.settings_p1();
    s.fee_bps = 100; // different settings, same admin and id
    assert_err(w.create(Adm, &s), 0); // System AccountAlreadyInUse (F4)
    assert_eq!(w.data(&p.pool), before, "first pool must be unchanged");
    // same admin, another id: fine
    s.pool_id = 2;
    w.create(Adm, &s).unwrap();
    // another admin, same id 1: fine
    let s1 = w.settings_p1();
    w.create(Adm2, &s1).unwrap();
}

#[test]
fn req_52_zero_ltv_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.max_ltv_bps = 0;
    assert_err(w.create(Adm, &s), 6003);
    s.max_ltv_bps = 1;
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_53_attestor_is_admin_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.attestor = w.key(Adm);
    assert_err(w.create(Adm, &s), 6005);
    s.attestor = w.key(Att);
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_54_attestor_in_committee_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.committee = vec![w.key(MA), w.key(Att)];
    s.threshold = 1;
    assert_err(w.create(Adm, &s), 6006);
    s.committee = vec![w.key(MA), w.key(MB)];
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_55_token2022_mint_refused() {
    let mut w = World::new();
    let t22 = w.token2022_mint();
    let s = w.settings_p1();
    assert_err(w.create_with_mint(Adm, t22, &s), 3007); // Anchor AccountOwnedByWrongProgram (F4)
    let p = w.pool_keys(Adm, 1, t22);
    assert!(!w.exists(&p.pool));
    w.create(Adm, &s).unwrap(); // classic mint, same id
}

#[test]
fn req_56_zero_loan_term_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.loan_term_secs = 0;
    assert_err(w.create(Adm, &s), 6007);
    s.loan_term_secs = -1; // F2
    assert_err(w.create(Adm, &s), 6007);
    s.loan_term_secs = 1;
    w.create(Adm, &s).unwrap();
}

#[test]
fn req_57_zero_attestation_age_refused() {
    let mut w = World::new();
    let mut s = w.settings_p1();
    s.max_attestation_age_secs = 0;
    assert_err(w.create(Adm, &s), 6008);
    s.max_attestation_age_secs = -1; // F2
    assert_err(w.create(Adm, &s), 6008);
    s.max_attestation_age_secs = 1;
    w.create(Adm, &s).unwrap();
}
