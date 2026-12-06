//! Rules REQ-150 to REQ-154: one seeded sequence over two pools, every rule checked after every step.
use crate::common::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

#[derive(Default, Clone)]
struct Book {
    deposits: u128,
    interest: u128, // repaid amount - principal
    payouts: u128,
    written_off: u128,
    notes: Vec<Note>,
    loans: Vec<([u8; 32], u64)>, // (commitment, principal) still Drawn
}

fn check(w: &World, p: &PoolRef, b: &Book, label: &str) {
    let s = w.pool_state(p);
    let v = (s.idle_usdc + s.total_outstanding) as u128;
    // REQ-150 (erratum E1: interest, not the whole repaid amount)
    assert_eq!(v, b.deposits + b.interest - b.payouts - b.written_off, "REQ-150 after {label}");
    // REQ-152
    assert!(s.idle_usdc <= w.vault_bal(p), "REQ-152 idle <= vault after {label}");
    // REQ-153
    let sum: u64 = b.notes.iter().map(|n| n.shares).sum();
    assert_eq!(s.total_shares, sum, "REQ-153 S == unspent note shares after {label}");
    assert_eq!(w.chain_root(p), p.notes.root(), "mirror tree == chain after {label}");
}

#[test]
fn rules_sequence_two_pools() {
    let seed: u64 = std::env::var("RULES_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x5eed_2026);
    let steps: usize = std::env::var("RULES_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut rng = Rng(seed | 1);
    let mut w = World::new();
    let mut pools = [w.q1(), w.q2()];
    let mut books = [Book::default(), Book::default()];
    let mut salt = 100u64;
    let mut reached = [0usize; 7];

    for step in 0..steps {
        let i = rng.below(2) as usize;
        let action = rng.below(8);
        let s0 = w.pool_state(&pools[i]);
        let (v0, sh0, vault0) = (s0.idle_usdc + s0.total_outstanding, s0.total_shares, w.vault_bal(&pools[i]));
        let other_vault0 = w.vault_bal(&pools[1 - i]);
        let mut wrote_off = false;
        let mut vault_may_drop = false;
        let label = format!("step {step} action {action} pool {i}");
        match action {
            0 | 1 => {
                let who = if rng.below(2) == 0 { Who::Inv } else { Who::Inv2 };
                let amt = u(100 + rng.below(4_900));
                if let Ok(n) = w.deposit(&mut pools[i], who, amt) {
                    books[i].deposits += amt as u128;
                    books[i].notes.push(n);
                    reached[0] += 1;
                }
            }
            2 => {
                let idle = s0.idle_usdc;
                if idle >= u(100) {
                    let amt = u(100) + rng.below(idle.min(u(3_000)) - u(100) + 1);
                    salt += 1;
                    let rec = if rng.below(2) == 0 { Who::A1 } else { Who::A2 };
                    let a = w.make_draw(&pools[i], &DrawSpec { amount: amt, collateral: amt * 2, salt, recipient: rec, ..Default::default() });
                    // A random signer first: must be refused and move nothing.
                    let ixs = vec![World::cu_ix(400_000), w.ed_ix(a.signer, &a.msg), w.ix_draw(&pools[i], &a, w.key(Who::X))];
                    assert!(w.send(ixs, Who::X).is_err());
                    assert_eq!(w.vault_bal(&pools[i]), vault0, "REQ-154 refused draw moved USDC");
                    w.send_draw(&pools[i], &a).expect("draw");
                    books[i].loans.push((a.loan_commitment, amt));
                    vault_may_drop = true;
                    reached[1] += 1;
                }
            }
            3 => {
                if !books[i].loans.is_empty() {
                    let k = rng.below(books[i].loans.len() as u64) as usize;
                    let (c, principal) = books[i].loans.remove(k);
                    let pay = principal + rng.below(principal / 10 + 1);
                    w.repay(&pools[i], &c, Who::Inv2, pay).expect("repay");
                    books[i].interest += (pay - principal) as u128;
                    reached[2] += 1;
                }
            }
            4 => {
                if !books[i].loans.is_empty() && rng.below(3) == 0 {
                    let (c, principal) = books[i].loans.remove(0);
                    let due = w.loan_state(&pools[i].key, &c).due_at;
                    if w.now() <= due {
                        w.set_time(due + 1);
                    }
                    w.write_off(&pools[i], &c, Who::Adm).expect("write-off");
                    books[i].written_off += principal as u128;
                    wrote_off = true;
                    reached[3] += 1;
                }
            }
            5 | 6 => {
                if !books[i].notes.is_empty() {
                    let k = rng.below(books[i].notes.len() as u64) as usize;
                    let note = books[i].notes[k].clone();
                    if note.shares > 0 {
                        let wsh = 1 + rng.below(note.shares);
                        let st = w.pool_state(&pools[i]);
                        let payout = ((wsh as u128 * (st.idle_usdc + st.total_outstanding) as u128) / st.total_shares as u128) as u64;
                        if payout > 0 && payout <= st.idle_usdc {
                            salt += 1;
                            let a = w.make_withdraw(&pools[i], &note, &WSpec { w: wsh, change_tag: salt, ..Default::default() });
                            let (change, _) = w.send_withdraw(&mut pools[i], &a, Who::Rel).expect("withdraw");
                            books[i].notes.remove(k);
                            books[i].notes.push(change);
                            books[i].payouts += payout as u128;
                            vault_may_drop = true;
                            reached[4] += 1;
                        }
                    }
                }
            }
            _ => {
                if rng.below(2) == 0 {
                    w.donate(&pools[i], u(1 + rng.below(50)));
                    let s = w.pool_state(&pools[i]);
                    assert_eq!((s.idle_usdc + s.total_outstanding, s.total_shares), (v0, sh0), "REQ-152 donation counted");
                    reached[5] += 1;
                } else {
                    w.warp(1 + rng.below(5 * DAY as u64) as i64);
                    reached[6] += 1;
                }
            }
        }
        // REQ-154: only a draw or a withdraw may lower a vault; the other pool's vault never drops.
        if !vault_may_drop {
            assert!(w.vault_bal(&pools[i]) >= vault0, "REQ-154 vault dropped after {label}");
        }
        assert!(w.vault_bal(&pools[1 - i]) >= other_vault0, "REQ-154 other vault dropped after {label}");
        // REQ-151
        let s1 = w.pool_state(&pools[i]);
        if !wrote_off && sh0 > 0 && s1.total_shares > 0 {
            assert!(price_not_lower(v0, sh0, s1.idle_usdc + s1.total_outstanding, s1.total_shares), "REQ-151 after {label}");
        }
        for j in 0..2 {
            check(&w, &pools[j], &books[j], &label);
        }
    }
    println!("rules sequence seed {seed}: reached deposit/draw/repay/write-off/withdraw/donate/warp = {reached:?}");
    assert!(reached[0] > 0 && reached[1] > 0 && reached[2] > 0 && reached[4] > 0, "sequence too short: {reached:?}");
}
