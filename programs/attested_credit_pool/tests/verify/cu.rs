//! Compute units per instruction on the happy path (worst realistic case where it differs:
//! a 5-member committee, a first deposit that creates the share account).
//! Prints a table; run with `-- --nocapture`. Each must stay under the 200,000 CU default per
//! instruction, so no client needs a compute-budget instruction.
use crate::adv::*;
use crate::common::*;
use Who::*;

const LIMIT: u64 = 200_000;

#[test]
fn compute_units_per_instruction() {
    let mut w = World::new();
    let mut rows: Vec<(&str, u64)> = Vec::new();
    let mut run = |w: &mut World, name: &'static str, ix, who| {
        let cu = send_cu(w, ix, who).unwrap_or_else(|e| panic!("{name} failed:\n{e}"));
        rows.push((name, cu));
    };

    // IX-01: 3 members (P1) and 5 members
    let s3 = w.settings_p1();
    let ix = w.ix_create_pool(w.key(Adm), w.usdc, &s3);
    run(&mut w, "IX-01 create_pool (3 members)", ix, Adm);
    let mut s5 = w.settings_p1();
    s5.pool_id = 9;
    s5.committee = [MA, MB, MC, MD, ME].iter().map(|m| w.key(*m)).collect();
    s5.threshold = 5;
    let ix = w.ix_create_pool(w.key(Adm), w.usdc, &s5);
    run(&mut w, "IX-01 create_pool (5 members)", ix, Adm);
    let p = w.pool_keys(Adm, 1, w.usdc);

    // IX-02
    let k = w.key(Inv);
    let dep = |w: &World, amount| w.ix_deposit(k, p.pool, w.usdc, p.share_mint, p.vault, w.usdc_ata(Inv), w.share_ata(&p, Inv), amount);
    let ix = dep(&w, u(2_000));
    run(&mut w, "IX-02 deposit (first, creates share ATA)", ix, Inv);
    let ix = dep(&w, u(1_000));
    run(&mut w, "IX-02 deposit (later)", ix, Inv);

    // IX-03 to IX-07
    let h = w.ev(Bor, 0);
    let loan = w.loan_pda(&p, Bor, 0);
    let ix = w.ix_request(w.key(Bor), p.pool, loan, w.evidence_pda(&p, &h), 0, u(500), h);
    run(&mut w, "IX-03 request_loan", ix, Bor);
    let ix = w.ix_attest(w.key(Att), p.pool, loan, u(1_000), h);
    run(&mut w, "IX-04 attest_collateral", ix, Att);
    let ix = w.ix_approve(w.key(MA), p.pool, loan);
    run(&mut w, "IX-05 approve_loan (member 0)", ix, MA);
    let ix = w.ix_approve(w.key(MC), p.pool, loan);
    run(&mut w, "IX-05 approve_loan (member 2)", ix, MC);
    let ix = w.ix_draw(w.key(Bor), p.pool, loan, w.usdc, p.vault, w.usdc_ata(Bor));
    run(&mut w, "IX-06 draw_loan", ix, Bor);
    let ix = w.ix_repay(w.key(Bor), p.pool, loan, w.usdc, p.vault, w.usdc_ata(Bor));
    run(&mut w, "IX-07 repay_loan", ix, Bor);

    // IX-08
    let ix = w.ix_withdraw(k, p.pool, w.usdc, p.share_mint, p.vault, w.usdc_ata(Inv), w.share_ata(&p, Inv), u(100));
    run(&mut w, "IX-08 withdraw", ix, Inv);

    // IX-09
    let loan2 = w.drawn(&p, Bor, 1, u(500), u(1_000));
    let due = w.loan_state(&loan2).due_at;
    w.set_time(due + 1);
    let ix = w.ix_write_off(w.key(Adm), p.pool, loan2);
    run(&mut w, "IX-09 write_off_loan", ix, Adm);

    eprintln!("\n| Instruction | Compute units |\n|---|---|");
    for (name, cu) in &rows {
        eprintln!("| {name} | {cu} |");
    }
    for (name, cu) in &rows {
        assert!(*cu < LIMIT, "{name} uses {cu} CU, over {LIMIT}");
    }
}
