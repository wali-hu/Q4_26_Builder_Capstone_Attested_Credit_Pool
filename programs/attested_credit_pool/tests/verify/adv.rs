//! Helpers for the adversarial tests: a two-pool scene with loans in every state, forged accounts,
//! account snapshots and a sender that returns compute units.
#![allow(dead_code)]
use crate::common::*;
use anchor_lang::solana_program::instruction::Instruction;
use litesvm_token::{CreateAccount, CreateAssociatedTokenAccount, MintTo};
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;
use Who::*;

// Anchor 1.1.2 framework codes (anchor-lang-error-1.1.2/src/lib.rs, enum order).
pub const SEEDS: u32 = 2006;
pub const ADDRESS: u32 = 2012;
pub const TOKEN_MINT: u32 = 2014;
pub const TOKEN_OWNER: u32 = 2015;
pub const DISCRIMINATOR: u32 = 3002;
pub const WRONG_OWNER: u32 = 3007;
pub const WRONG_PROGRAM_ID: u32 = 3008;
// Program codes (docs/SPEC.md).
pub const WRONG_MINT: u32 = 6011;
pub const WRONG_POOL: u32 = 6016;
pub const MATH_OVERFLOW: u32 = 6032;

/// Two pools with deposits and, in each pool, one loan per state.
/// P1 (admin Adm, attestor Att, committee MA MB MC, threshold 2): borrower Bor, nonces 0 to 3.
/// P2 (admin Adm2, attestor Att2, committee MD ME, threshold 1): borrower Bor2, nonces 0 to 3.
/// Inv holds shares in P1 and P2, Inv2 holds shares in P1 and P2.
pub struct Scene {
    pub w: World,
    pub p1: PoolKeys,
    pub p2: PoolKeys,
    pub fake: Pubkey,
    pub l1: [Pubkey; 4], // requested, attested, approved, drawn
    pub l2: [Pubkey; 4],
}

pub fn scene() -> Scene {
    let mut w = World::new();
    let fake = w.fake_mint();
    let p1 = w.p1();
    let p2 = w.p2();
    w.deposit(&p1, Inv, u(5_000)).unwrap();
    w.deposit(&p1, Inv2, u(1_000)).unwrap();
    w.deposit(&p2, Inv2, u(5_000)).unwrap();
    w.deposit(&p2, Inv, u(1_000)).unwrap();
    let l1 = [
        w.requested(&p1, Bor, 0, u(500)),
        w.attested(&p1, Bor, 1, u(500), u(1_000)),
        w.approved(&p1, Bor, 2, u(500), u(1_000)),
        w.drawn(&p1, Bor, 3, u(500), u(1_000)),
    ];
    let l2 = [
        w.requested(&p2, Bor2, 0, u(500)),
        w.attested(&p2, Bor2, 1, u(500), u(1_000)),
        w.approved(&p2, Bor2, 2, u(500), u(1_000)),
        w.drawn(&p2, Bor2, 3, u(500), u(1_000)),
    ];
    Scene { w, p1, p2, fake, l1, l2 }
}

impl Scene {
    /// Every account a refused action must leave unchanged (pools, vaults, share mints, loans,
    /// the main wallets' token accounts).
    pub fn watched(&self) -> Vec<Pubkey> {
        let w = &self.w;
        let mut v = vec![
            self.p1.pool,
            self.p2.pool,
            self.p1.vault,
            self.p2.vault,
            self.p1.share_mint,
            self.p2.share_mint,
        ];
        v.extend(self.l1);
        v.extend(self.l2);
        for who in [Inv, Inv2, Bor, Bor2, X] {
            v.push(w.usdc_ata(who));
            v.push(w.share_ata(&self.p1, who));
            v.push(w.share_ata(&self.p2, who));
        }
        v
    }
}

/// Lamports and data of each account (missing account = (0, empty)).
pub fn snap(w: &World, keys: &[Pubkey]) -> Vec<(u64, Vec<u8>)> {
    keys.iter()
        .map(|k| w.svm.get_account(k).map(|a| (a.lamports, a.data)).unwrap_or_default())
        .collect()
}

/// Sends one instruction and returns the compute units it used.
pub fn send_cu(w: &mut World, ix: Instruction, signer: Who) -> Result<u64, String> {
    let kp = w.kp(signer);
    let msg = Message::new_with_blockhash(&[ix], Some(&kp.pubkey()), &w.svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&kp]).unwrap();
    let res = w
        .svm
        .send_transaction(tx)
        .map(|m| m.compute_units_consumed)
        .map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")));
    w.svm.expire_blockhash();
    res
}

/// A classic token account of `mint` owned by `owner` at a fresh, non-ATA address.
pub fn token_account(w: &mut World, mint: &Pubkey, owner: &Pubkey, amount: u64) -> Pubkey {
    let auth = w.mint_auth.insecure_clone();
    let acc = CreateAccount::new(&mut w.svm, &auth, mint).owner(owner).send().unwrap();
    if amount > 0 {
        MintTo::new(&mut w.svm, &auth, mint, &acc, amount).send().unwrap();
    }
    w.svm.expire_blockhash();
    acc
}

/// ATA(owner, mint), created for real.
pub fn ata(w: &mut World, mint: &Pubkey, owner: &Pubkey) -> Pubkey {
    let auth = w.mint_auth.insecure_clone();
    let acc = CreateAssociatedTokenAccount::new(&mut w.svm, &auth, mint).owner(owner).send().unwrap();
    w.svm.expire_blockhash();
    acc
}

/// A copy of `from` (lamports and data, `edit` applied) at a new address, owned by `owner`.
pub fn forge(w: &mut World, from: &Pubkey, owner: Pubkey, edit: impl FnOnce(&mut Vec<u8>)) -> Pubkey {
    let mut acc = w.svm.get_account(from).unwrap();
    edit(&mut acc.data);
    acc.owner = owner;
    let k = Keypair::new().pubkey();
    w.svm.set_account(k, acc).unwrap();
    k
}

/// Replaces every occurrence of account `from` in the instruction with `to`.
pub fn swap_account(mut ix: Instruction, from: Pubkey, to: Pubkey) -> Instruction {
    for m in ix.accounts.iter_mut() {
        if m.pubkey == from {
            m.pubkey = to;
        }
    }
    ix
}

/// The transaction was refused with `code` and no watched account changed.
pub fn refused(s: &mut Scene, ix: Instruction, signer: Who, code: Option<u32>, what: &str) {
    let keys = s.watched();
    let before = snap(&s.w, &keys);
    let res = s.w.send_ix(ix, signer);
    match (code, &res) {
        (_, Ok(())) => panic!("{what}: must be refused but succeeded"),
        (Some(c), Err(e)) => assert!(e.contains(&format!("Custom({c})")), "{what}: expected Custom({c}), got\n{e}"),
        (None, Err(_)) => {}
    }
    assert!(snap(&s.w, &keys) == before, "{what}: a refused action changed state");
}
