//! UC-01 Create a lending pool (IX-101).
use crate::common::*;

#[test]
fn req_101_create_pool_records_settings() {
    let mut w = World::new();
    let p = w.create_bare(Who::Adm, 1, 6_000);
    let s = w.pool_state(&p);
    assert_eq!(s.admin, w.key(Who::Adm));
    assert_eq!(s.pool_id, 1);
    assert_eq!(s.usdc_mint, w.usdc);
    assert_eq!(s.relayer, w.key(Who::Rel));
    assert_eq!(s.viewing_pubkey, p.viewing_pub);
    assert_eq!(s.max_ltv_bps, 6_000);
    assert_eq!(s.loan_term_secs, 90 * DAY);
    assert_eq!(s.max_attestation_age_secs, 30 * DAY);
    assert_eq!(s.attestor, Pubkey::default(), "attestor unset");
    assert_eq!(s.kyc_root, [0u8; 32], "KYC root unset");
    assert_eq!((s.idle_usdc, s.total_outstanding, s.total_shares, s.audit_count), (0, 0, 0, 0));
    let t = w.tree_state(&p);
    assert_eq!(t.pool, p.key);
    assert_eq!(t.next_index, 0);
    assert_eq!(t.root_index, 0);
    assert_eq!(t.roots[0], zeros(TREE_DEPTH)[TREE_DEPTH], "roots[0] = depth-20 zero root");
    assert!(w.exists(&p.vault));
    assert_eq!(w.vault_bal(&p), 0);
}

#[test]
fn req_102_max_ltv_out_of_range_refused() {
    let mut w = World::new();
    let (rel, vp) = (w.key(Who::Rel), x25519_pub(&viewing_secret()));
    for (id, ltv) in [(1u64, 1u16), (2, 10_000)] {
        let ix = w.ix_create_pool(Who::Adm, id, w.usdc, rel, vp, ltv, 90 * DAY, 30 * DAY);
        w.send_ix(ix, Who::Adm).expect("valid LTV");
    }
    for (id, ltv) in [(3u64, 0u16), (4, 10_001)] {
        let ix = w.ix_create_pool(Who::Adm, id, w.usdc, rel, vp, ltv, 90 * DAY, 30 * DAY);
        assert_err(w.send_ix(ix, Who::Adm), 6000);
        assert!(!w.exists(&w.pool_pda(&w.key(Who::Adm), id)));
    }
}

#[test]
fn req_103_non_positive_term_or_age_refused() {
    let mut w = World::new();
    let (rel, vp) = (w.key(Who::Rel), x25519_pub(&viewing_secret()));
    let ix = w.ix_create_pool(Who::Adm, 1, w.usdc, rel, vp, 6_000, 1, 1);
    w.send_ix(ix, Who::Adm).expect("1 second each");
    for (id, term) in [(2u64, 0i64), (3, -1)] {
        let ix = w.ix_create_pool(Who::Adm, id, w.usdc, rel, vp, 6_000, term, 30 * DAY);
        assert_err(w.send_ix(ix, Who::Adm), 6001);
    }
    for (id, age) in [(4u64, 0i64), (5, -1)] {
        let ix = w.ix_create_pool(Who::Adm, id, w.usdc, rel, vp, 6_000, 90 * DAY, age);
        assert_err(w.send_ix(ix, Who::Adm), 6002);
    }
}

#[test]
fn req_104_same_admin_and_id_refused() {
    let mut w = World::new();
    w.create_bare(Who::Adm, 1, 6_000);
    w.create_bare(Who::Adm, 2, 6_000);
    let (rel, vp) = (w.key(Who::Rel), x25519_pub(&viewing_secret()));
    let ix = w.ix_create_pool(Who::Adm, 1, w.usdc, rel, vp, 5_000, 90 * DAY, 30 * DAY);
    assert_err(w.send_ix(ix, Who::Adm), 0);
}

#[test]
fn req_105_token_2022_mint_refused() {
    let mut w = World::new();
    w.create_bare(Who::Adm, 1, 6_000);
    let m = w.token2022_mint();
    let (rel, vp) = (w.key(Who::Rel), x25519_pub(&viewing_secret()));
    let ix = w.ix_create_pool(Who::Adm, 2, m, rel, vp, 6_000, 90 * DAY, 30 * DAY);
    assert_err(w.send_ix(ix, Who::Adm), 3007);
}
