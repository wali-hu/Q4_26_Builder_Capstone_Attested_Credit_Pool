//! Rules fuzz (docs/SPEC.md "Rules"): seeded random action sequences over two pools with different
//! attestors and committees, random signers, loans of the other pool and a fake mint.
//! Every rule (REQ-43, 44, 45, 46, 49, 59, 77, 78) is checked after every step.
//! Override with FUZZ_SEED=<u64> FUZZ_STEPS=<n> cargo test rules_fuzz -- --nocapture
use crate::common::*;
use std::collections::BTreeMap;
use Who::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len() as u64) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    Deposit,
    Request,
    Attest,
    Approve,
    Draw,
    Repay,
    Withdraw,
    WriteOff,
    Warp,
    Donate,
}
const WEIGHTS: [(Act, u64); 10] = [
    (Act::Deposit, 12),
    (Act::Request, 12),
    (Act::Attest, 14),
    (Act::Approve, 18),
    (Act::Draw, 14),
    (Act::Repay, 10),
    (Act::Withdraw, 8),
    (Act::WriteOff, 6),
    (Act::Warp, 4),
    (Act::Donate, 2),
];

/// Harness-side totals for REQ-43.
#[derive(Default, Clone, Copy, Debug)]
struct Totals {
    deposits: u64,
    fees: u64,
    withdrawals: u64,
    written_off: u64,
}

struct PoolCtx {
    keys: PoolKeys,
    committee: Vec<Who>,
    totals: Totals,
}

struct LoanRec {
    pool: usize,
    key: Pubkey,
    borrower: Who,
    hash: [u8; 32],
    attested_by_attestor: bool,
}

const INVESTORS: [Who; 3] = [Inv, Inv2, X];
const BORROWERS: [Who; 4] = [Bor, Bor2, MA, X];

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default)
}

#[test]
fn rules_fuzz_two_pools() {
    let seed = env_u64("FUZZ_SEED", 0xC0FF_EE11);
    let steps = env_u64("FUZZ_STEPS", 400);
    let mut r = Rng(seed | 1);
    let mut w = World::new();
    let fake = w.fake_mint();
    let p1 = w.p1();
    let p2 = w.p2();
    let mut pools = [
        PoolCtx { keys: p1, committee: vec![MA, MB, MC], totals: Totals::default() },
        PoolCtx { keys: p2, committee: vec![MD, ME], totals: Totals::default() },
    ];
    let mut loans: Vec<LoanRec> = Vec::new();
    let mut nonce = 0u64;
    let mut stats: BTreeMap<(Act, bool), u32> = BTreeMap::new();
    let total_weight: u64 = WEIGHTS.iter().map(|x| x.1).sum();

    for step in 0..steps {
        // ----- choose the action -----
        let mut roll = r.below(total_weight);
        let mut act = Act::Warp;
        for (a, wt) in WEIGHTS {
            if roll < wt {
                act = a;
                break;
            }
            roll -= wt;
        }
        let loan_action = matches!(act, Act::Attest | Act::Approve | Act::Draw | Act::Repay | Act::WriteOff);
        if loan_action && loans.is_empty() {
            continue;
        }

        // ----- snapshot both pools -----
        let snap = |w: &World, c: &PoolCtx| (w.data(&c.keys.pool), w.vault_bal(&c.keys), w.supply(&c.keys), w.value(&c.keys));
        let before: Vec<_> = pools.iter().map(|c| snap(&w, c)).collect();

        let mut i = r.below(2) as usize; // pool the action is sent to
        let mut must_refuse = false;
        let mut code: Option<u32> = None;
        let mut signer = Inv;
        let mut li: Option<usize> = None; // loan record used
        let mut loan_before: Vec<u8> = Vec::new();
        let mut loan_amount = 0u64;
        let mut loan_fee = 0u64;
        let mut investor_usdc_before = 0u64;

        // loan actions: pick a recent loan; 10% of the time send it to the other pool
        let mut foreign = false;
        if loan_action {
            let n = loans.len() as u64;
            // Loan choice (changed 2 Dec 2026 with approval; the rule checks are unchanged).
            // 50%: pure random, one of the 6 most recent loans in any state (as before).
            // 50%: steered, a loan in a state where this action can succeed, so every run reaches
            // the whole flow (attest, approve, draw, repay, write-off). The program still decides.
            let now = w.now();
            let ready: Vec<usize> = (0..loans.len())
                .filter(|&k| {
                    let l = w.loan_state(&loans[k].key);
                    let ps = w.pool_state(&pools[loans[k].pool].keys);
                    // an attested loan that could still be drawn: fresh attestation, LTV within the limit
                    let drawable = l.status == LoanStatus::Attested
                        && now - l.attested_at <= ps.max_attestation_age_secs
                        && (l.amount as u128) * 10_000
                            <= (l.collateral_value as u128) * (ps.max_ltv_bps as u128);
                    match act {
                        Act::Attest => l.status == LoanStatus::Requested,
                        Act::Approve => drawable && l.approval_count < ps.threshold,
                        Act::Draw => drawable && l.approval_count >= ps.threshold && ps.idle_usdc >= l.amount,
                        // even-numbered loans belong to borrowers who repay (late or not); odd-numbered
                        // loans default and are left for the write-off once overdue
                        Act::Repay => l.status == LoanStatus::Drawn && k % 2 == 0,
                        _ => l.status == LoanStatus::Drawn && now > l.due_at && k % 2 == 1,
                    }
                })
                .collect();
            let idx = if !ready.is_empty() && r.chance(50) {
                ready[r.below(ready.len() as u64) as usize]
            } else {
                (n - 1 - r.below(n.min(6))) as usize
            };
            li = Some(idx);
            foreign = r.chance(10);
            i = if foreign { 1 - loans[idx].pool } else { loans[idx].pool };
            loan_before = w.data(&loans[idx].key);
            let l = w.loan_state(&loans[idx].key);
            loan_amount = l.amount;
            loan_fee = l.fee;
            if foreign {
                must_refuse = true;
                code = Some(6016); // REQ-77
            }
        }
        let p = pools[i].keys;

        let res: Res = match act {
            Act::Deposit => {
                signer = r.pick(&INVESTORS);
                let amount = if r.chance(15) { r.below(5) } else { u(1 + r.below(2_000)) };
                if r.chance(10) {
                    must_refuse = true;
                    code = Some(6011); // REQ-49
                    let k = w.key(signer);
                    let ix = w.ix_deposit(
                        k,
                        p.pool,
                        fake,
                        p.share_mint,
                        get_associated_token_address(&p.pool, &fake),
                        get_associated_token_address(&k, &fake),
                        get_associated_token_address(&k, &p.share_mint),
                        amount,
                    );
                    w.send_ix(ix, signer)
                } else {
                    let res = w.deposit(&p, signer, amount);
                    if res.is_ok() {
                        pools[i].totals.deposits += amount;
                    }
                    res
                }
            }
            Act::Request => {
                signer = r.pick(&BORROWERS);
                nonce += 1;
                let amount = if r.chance(5) { 0 } else { u(1 + r.below(800)) };
                let reuse: Vec<[u8; 32]> = loans.iter().filter(|l| l.pool == i).map(|l| l.hash).collect();
                let hash = if !reuse.is_empty() && r.chance(10) {
                    must_refuse = true;
                    code = Some(0); // REQ-61, System AccountAlreadyInUse
                    reuse[r.below(reuse.len() as u64) as usize]
                } else {
                    w.ev(signer, nonce)
                };
                let res = w.request(&p, signer, nonce, amount, hash);
                if res.is_ok() {
                    loans.push(LoanRec {
                        pool: i,
                        key: w.loan_pda(&p, signer, nonce),
                        borrower: signer,
                        hash,
                        attested_by_attestor: false,
                    });
                }
                res
            }
            Act::Attest => {
                let l = &loans[li.unwrap()];
                signer = if foreign || r.chance(75) { p.att } else { r.pick(&ALL) };
                if !foreign && signer != p.att {
                    must_refuse = true;
                }
                let value = if r.chance(5) { 0 } else { loan_amount * (1 + r.below(3)) };
                let hash = if r.chance(90) { l.hash } else { [r.next() as u8; 32] };
                w.attest(&p, signer, l.key, value, hash)
            }
            Act::Approve => {
                let l = &loans[li.unwrap()];
                signer = if foreign || r.chance(80) { r.pick(&pools[i].committee) } else { r.pick(&ALL) };
                if !foreign && !pools[i].committee.contains(&signer) {
                    must_refuse = true;
                }
                w.approve(&p, signer, l.key)
            }
            Act::Draw | Act::Repay => {
                let l = &loans[li.unwrap()];
                let fake_mint = !foreign && r.chance(8);
                signer = if foreign || fake_mint || r.chance(85) { l.borrower } else { r.pick(&ALL) };
                if signer != l.borrower {
                    must_refuse = true; // REQ-45 (draw), REQ-33 (repay)
                }
                if fake_mint {
                    must_refuse = true;
                    code = Some(6011); // REQ-49
                    let k = w.key(signer);
                    let (fv, fa) = (get_associated_token_address(&p.pool, &fake), get_associated_token_address(&k, &fake));
                    let ix = if act == Act::Draw {
                        w.ix_draw(k, p.pool, l.key, fake, fv, fa)
                    } else {
                        w.ix_repay(k, p.pool, l.key, fake, fv, fa)
                    };
                    w.send_ix(ix, signer)
                } else if act == Act::Draw {
                    w.draw(&p, signer, l.key)
                } else {
                    let res = w.repay(&p, signer, l.key);
                    if res.is_ok() {
                        pools[i].totals.fees += loan_fee;
                    }
                    res
                }
            }
            Act::Withdraw => {
                signer = r.pick(&INVESTORS);
                let held = w.shares_of(&p, signer);
                let shares = match r.below(10) {
                    0 => 0,
                    1 => held + 1,
                    2 => 1,
                    _ => {
                        if held > 0 {
                            1 + r.below(held)
                        } else {
                            0
                        }
                    }
                };
                investor_usdc_before = w.usdc_of(signer);
                if r.chance(8) {
                    must_refuse = true;
                    code = Some(6011); // REQ-49
                    let k = w.key(signer);
                    let ix = w.ix_withdraw(
                        k,
                        p.pool,
                        fake,
                        p.share_mint,
                        get_associated_token_address(&p.pool, &fake),
                        get_associated_token_address(&k, &fake),
                        get_associated_token_address(&k, &p.share_mint),
                        shares,
                    );
                    w.send_ix(ix, signer)
                } else {
                    let res = w.withdraw(&p, signer, shares);
                    if res.is_ok() {
                        pools[i].totals.withdrawals += w.usdc_of(signer) - investor_usdc_before;
                    }
                    res
                }
            }
            Act::WriteOff => {
                let l = &loans[li.unwrap()];
                signer = if foreign || r.chance(80) { p.adm } else { r.pick(&ALL) };
                if signer != p.adm {
                    must_refuse = true; // REQ-72
                }
                let res = w.write_off(&p, signer, l.key);
                if res.is_ok() {
                    pools[i].totals.written_off += loan_amount;
                }
                res
            }
            Act::Warp => {
                // warp (changed 2 Dec 2026 with approval): short steps of up to 5 days keep
                // attestations fresh long enough to be drawn; when a defaulting borrower (odd-numbered
                // loan, see the loan choice) has a drawn loan, the warp jumps past a whole 90-day loan
                // term so that write-offs can happen
                let defaulter_drawn = (0..loans.len())
                    .any(|k| k % 2 == 1 && w.loan_state(&loans[k].key).status == LoanStatus::Drawn);
                let dt = if defaulter_drawn { 91 * DAY } else { r.below(5 * DAY as u64) as i64 };
                w.warp(dt);
                Ok(())
            }
            Act::Donate => {
                w.donate(&p, u(1 + r.below(100)));
                Ok(())
            }
        };
        *stats.entry((act, res.is_ok())).or_default() += 1;
        let ctx = format!("step {step} seed {seed:#x}: {act:?} pool {i} signer {signer:?} foreign {foreign}");

        // ----- refusals that the rules demand (REQ-45, 46, 49, 61, 72, 77) -----
        if must_refuse {
            match (&res, code) {
                (Ok(()), _) => panic!("{ctx}: must be refused but succeeded"),
                (Err(e), Some(c)) => assert!(e.contains(&format!("Custom({c})")), "{ctx}: expected Custom({c}), got\n{e}"),
                (Err(_), None) => {}
            }
        }
        // a refused action changes nothing (both pools and the loan)
        if res.is_err() {
            for (j, c) in pools.iter().enumerate() {
                assert_eq!(snap(&w, c), before[j], "{ctx}: refused action changed pool {j}");
            }
            if let Some(idx) = li {
                assert_eq!(w.data(&loans[idx].key), loan_before, "{ctx}: refused action changed the loan");
            }
        }
        // successful attest by anyone but the pool's attestor is a REQ-46 failure
        if res.is_ok() && act == Act::Attest {
            let idx = li.unwrap();
            assert_eq!(signer, pools[loans[idx].pool].keys.att, "{ctx}: REQ-46 attested by a non-attestor");
            loans[idx].attested_by_attestor = true;
        }

        // ----- every rule, both pools -----
        for (j, c) in pools.iter().enumerate() {
            let s = w.pool_state(&c.keys);
            let t = c.totals;
            let (vault, supply, value) = (w.vault_bal(&c.keys), w.supply(&c.keys), w.value(&c.keys));
            let (_, vault0, supply0, value0) = &before[j];
            // REQ-43
            assert_eq!(
                s.idle_usdc as u128 + s.total_outstanding as u128,
                t.deposits as u128 + t.fees as u128 - t.withdrawals as u128 - t.written_off as u128,
                "{ctx}: REQ-43 broken in pool {j} ({t:?})"
            );
            // REQ-78
            assert!(s.idle_usdc <= vault, "{ctx}: REQ-78 recorded idle above vault in pool {j}");
            // REQ-44
            if res.is_ok() && act != Act::WriteOff && *supply0 > 0 && supply > 0 {
                assert!(price_not_lower(*value0, *supply0, value, supply), "{ctx}: REQ-44 share value fell in pool {j}");
            }
            // REQ-59
            if act == Act::Donate {
                assert_eq!((value, supply), (*value0, *supply0), "{ctx}: REQ-59 donation counted in pool {j}");
            }
            // REQ-45: pool USDC leaves only by a draw of the borrower's own loan or the investor's own withdrawal
            if vault < *vault0 {
                let out = vault0 - vault;
                assert!(res.is_ok() && j == i, "{ctx}: REQ-45 vault {j} fell without a successful action on it");
                match act {
                    Act::Draw => {
                        let l = &loans[li.unwrap()];
                        assert_eq!(signer, l.borrower, "{ctx}: REQ-45 draw paid a non-borrower");
                        assert_eq!(out, loan_amount, "{ctx}: REQ-45 draw paid a wrong amount");
                    }
                    Act::Withdraw => {
                        assert_eq!(out, w.usdc_of(signer) - investor_usdc_before, "{ctx}: REQ-45 withdrawal leak");
                    }
                    _ => panic!("{ctx}: REQ-45 vault {j} fell on {act:?}"),
                }
            }
            // REQ-49: the pools never hold the fake token
            assert_eq!(w.bal(&get_associated_token_address(&c.keys.pool, &fake)), 0, "{ctx}: REQ-49");
        }
        // REQ-46 and REQ-77: every paid-out loan was attested by its own pool's attestor and stays in its pool
        for l in &loans {
            let st = w.loan_state(&l.key);
            assert_eq!(st.pool, pools[l.pool].keys.pool, "{ctx}: REQ-77 loan moved pools");
            if matches!(st.status, LoanStatus::Drawn | LoanStatus::Repaid | LoanStatus::WrittenOff) {
                assert!(l.attested_by_attestor, "{ctx}: REQ-46 loan paid out without its attestor");
            }
        }
    }

    eprintln!("rules fuzz seed {seed:#x}, {steps} steps, (action, ok) counts: {stats:?}");
    // the run must reach every part of the flow, otherwise it proves nothing
    for a in [Act::Deposit, Act::Request, Act::Attest, Act::Approve, Act::Draw, Act::Repay, Act::Withdraw, Act::WriteOff] {
        assert!(stats.get(&(a, true)).copied().unwrap_or(0) > 0, "fuzz never succeeded at {a:?}: {stats:?}");
    }
}
