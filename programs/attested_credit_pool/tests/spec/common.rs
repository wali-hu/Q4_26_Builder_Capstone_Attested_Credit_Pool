//! Test world for the Attested Credit Pool spec tests (LiteSVM).
//! Every helper that sends a transaction returns `Res`; `Err` holds the error and the program logs.
#![allow(dead_code)]

pub use anchor_lang::prelude::{Clock, Pubkey};
use anchor_lang::{
    prelude::pubkey,
    solana_program::{instruction::Instruction, system_program},
    AccountDeserialize, InstructionData, ToAccountMetas,
};
use anchor_spl::associated_token;
pub use anchor_spl::associated_token::get_associated_token_address;
pub use attested_credit_pool::{
    constants::{EVIDENCE_SEED, LOAN_SEED, POOL_SEED, SHARES_SEED},
    state::{EvidenceRecord, Loan, LoanStatus, Pool},
};
use litesvm::LiteSVM;
pub use litesvm_token::spl_token::state::{Account as TokenAccount, Mint};
use litesvm_token::{get_spl_account, CreateAssociatedTokenAccount, CreateMint, MintTo};
pub use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
pub use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

pub const USDC: u64 = 1_000_000;
pub const DAY: i64 = 86_400;
pub const T0: i64 = 1_800_000_000;
pub const START_USDC: u64 = 1_000_000 * USDC;
pub const TOKEN_2022_ID: Pubkey = pubkey!("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");

/// Whole USDC to base units.
pub fn u(x: u64) -> u64 {
    x * USDC
}

pub type Res = Result<(), String>;

/// Every wallet in the test world. Committee member B (MB) is a different wallet from borrower Bor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Adm,
    Adm2,
    Att,
    Att2,
    MA,
    MB,
    MC,
    MD,
    ME,
    Bor,
    Bor2,
    Inv,
    Inv2,
    X,
}
pub const ALL: [Who; 14] = [
    Who::Adm,
    Who::Adm2,
    Who::Att,
    Who::Att2,
    Who::MA,
    Who::MB,
    Who::MC,
    Who::MD,
    Who::ME,
    Who::Bor,
    Who::Bor2,
    Who::Inv,
    Who::Inv2,
    Who::X,
];

#[derive(Clone, Debug)]
pub struct Settings {
    pub pool_id: u64,
    pub attestor: Pubkey,
    pub committee: Vec<Pubkey>,
    pub threshold: u8,
    pub max_ltv_bps: u16,
    pub fee_bps: u16,
    pub loan_term_secs: i64,
    pub max_attestation_age_secs: i64,
}

/// Addresses of one pool plus who acts for it in the helpers.
#[derive(Clone, Copy, Debug)]
pub struct PoolKeys {
    pub admin: Pubkey,
    pub pool_id: u64,
    pub pool: Pubkey,
    pub usdc: Pubkey,
    pub share_mint: Pubkey,
    pub vault: Pubkey,
    pub adm: Who,
    pub att: Who,
    /// Members used by `approved()` to reach the threshold.
    pub approvers: [Option<Who>; 2],
}

pub struct World {
    pub svm: LiteSVM,
    pub pid: Pubkey,
    pub keys: Vec<Keypair>,
    pub mint_auth: Keypair,
    pub usdc: Pubkey,
}

impl World {
    /// Program loaded, 14 wallets with 100 SOL and 1,000,000 USDC each, clock at T0.
    pub fn new() -> World {
        let pid = attested_credit_pool::id();
        let mut svm = LiteSVM::new();
        let bytes = include_bytes!(concat!(
            env!("CARGO_TARGET_TMPDIR"),
            "/../deploy/attested_credit_pool.so"
        ));
        svm.add_program(pid, bytes).unwrap();
        let keys: Vec<Keypair> = ALL.iter().map(|_| Keypair::new()).collect();
        let mint_auth = Keypair::new();
        svm.airdrop(&mint_auth.pubkey(), 100_000_000_000).unwrap();
        for k in &keys {
            svm.airdrop(&k.pubkey(), 100_000_000_000).unwrap();
        }
        let usdc = CreateMint::new(&mut svm, &mint_auth).decimals(6).send().unwrap();
        for k in &keys {
            let ata = CreateAssociatedTokenAccount::new(&mut svm, &mint_auth, &usdc)
                .owner(&k.pubkey())
                .send()
                .unwrap();
            MintTo::new(&mut svm, &mint_auth, &usdc, &ata, START_USDC).send().unwrap();
        }
        let mut w = World { svm, pid, keys, mint_auth, usdc };
        w.set_time(T0);
        w
    }

    pub fn kp(&self, who: Who) -> Keypair {
        self.keys[who as usize].insecure_clone()
    }
    pub fn key(&self, who: Who) -> Pubkey {
        self.keys[who as usize].pubkey()
    }

    // ---------- clock ----------

    pub fn now(&self) -> i64 {
        self.svm.get_sysvar::<Clock>().unix_timestamp
    }
    pub fn set_time(&mut self, t: i64) {
        let mut c: Clock = self.svm.get_sysvar();
        c.unix_timestamp = t;
        self.svm.set_sysvar(&c);
    }
    pub fn warp(&mut self, dt: i64) {
        let t = self.now() + dt;
        self.set_time(t);
    }

    // ---------- transactions ----------

    pub fn send_ix(&mut self, ix: Instruction, signer: Who) -> Res {
        let kp = self.kp(signer);
        let msg = Message::new_with_blockhash(&[ix], Some(&kp.pubkey()), &self.svm.latest_blockhash());
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&kp]).unwrap();
        let res = self
            .svm
            .send_transaction(tx)
            .map(|_| ())
            .map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")));
        self.svm.expire_blockhash();
        res
    }

    // ---------- addresses ----------

    pub fn pool_pda(&self, admin: &Pubkey, pool_id: u64) -> Pubkey {
        Pubkey::find_program_address(&[POOL_SEED, admin.as_ref(), &pool_id.to_le_bytes()], &self.pid).0
    }
    pub fn share_pda(&self, pool: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[SHARES_SEED, pool.as_ref()], &self.pid).0
    }
    pub fn loan_pda(&self, p: &PoolKeys, bor: Who, nonce: u64) -> Pubkey {
        self.loan_pda_raw(&p.pool, &self.key(bor), nonce)
    }
    pub fn loan_pda_raw(&self, pool: &Pubkey, borrower: &Pubkey, nonce: u64) -> Pubkey {
        Pubkey::find_program_address(
            &[LOAN_SEED, pool.as_ref(), borrower.as_ref(), &nonce.to_le_bytes()],
            &self.pid,
        )
        .0
    }
    pub fn evidence_pda(&self, p: &PoolKeys, hash: &[u8; 32]) -> Pubkey {
        Pubkey::find_program_address(&[EVIDENCE_SEED, p.pool.as_ref(), hash], &self.pid).0
    }
    /// Deterministic evidence hash, unique per (borrower, nonce).
    pub fn ev(&self, bor: Who, nonce: u64) -> [u8; 32] {
        let mut h = [0xEEu8; 32];
        h[0] = bor as u8;
        h[1..9].copy_from_slice(&nonce.to_le_bytes());
        h
    }
    pub fn usdc_ata(&self, who: Who) -> Pubkey {
        get_associated_token_address(&self.key(who), &self.usdc)
    }
    pub fn share_ata(&self, p: &PoolKeys, who: Who) -> Pubkey {
        get_associated_token_address(&self.key(who), &p.share_mint)
    }

    pub fn pool_keys(&self, adm: Who, pool_id: u64, usdc: Pubkey) -> PoolKeys {
        let admin = self.key(adm);
        let pool = self.pool_pda(&admin, pool_id);
        let share_mint = self.share_pda(&pool);
        PoolKeys {
            admin,
            pool_id,
            pool,
            usdc,
            share_mint,
            vault: get_associated_token_address(&pool, &usdc),
            adm,
            att: Who::Att,
            approvers: [Some(Who::MA), Some(Who::MC)],
        }
    }

    // ---------- pools ----------

    /// P1: attestor Att, committee [MA, MB, MC], threshold 2, LTV 6,000, fee 200, term 90 d, age 30 d, id 1.
    pub fn settings_p1(&self) -> Settings {
        Settings {
            pool_id: 1,
            attestor: self.key(Who::Att),
            committee: vec![self.key(Who::MA), self.key(Who::MB), self.key(Who::MC)],
            threshold: 2,
            max_ltv_bps: 6_000,
            fee_bps: 200,
            loan_term_secs: 90 * DAY,
            max_attestation_age_secs: 30 * DAY,
        }
    }
    /// P2 (admin Adm2): attestor Att2, committee [MD, ME], threshold 1, id 2, rest as P1.
    pub fn settings_p2(&self) -> Settings {
        Settings {
            pool_id: 2,
            attestor: self.key(Who::Att2),
            committee: vec![self.key(Who::MD), self.key(Who::ME)],
            threshold: 1,
            ..self.settings_p1()
        }
    }

    pub fn ix_create_pool(&self, admin: Pubkey, usdc_mint: Pubkey, s: &Settings) -> Instruction {
        let pool = self.pool_pda(&admin, s.pool_id);
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::CreatePool {
                pool_id: s.pool_id,
                attestor: s.attestor,
                committee: s.committee.clone(),
                threshold: s.threshold,
                max_ltv_bps: s.max_ltv_bps,
                fee_bps: s.fee_bps,
                loan_term_secs: s.loan_term_secs,
                max_attestation_age_secs: s.max_attestation_age_secs,
            }
            .data(),
            attested_credit_pool::accounts::CreatePool {
                admin,
                usdc_mint,
                pool,
                share_mint: self.share_pda(&pool),
                vault: get_associated_token_address(&pool, &usdc_mint),
                token_program: anchor_spl::token::ID,
                associated_token_program: associated_token::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn create(&mut self, adm: Who, s: &Settings) -> Res {
        let usdc = self.usdc;
        self.create_with_mint(adm, usdc, s)
    }
    pub fn create_with_mint(&mut self, adm: Who, mint: Pubkey, s: &Settings) -> Res {
        let ix = self.ix_create_pool(self.key(adm), mint, s);
        self.send_ix(ix, adm)
    }

    /// Creates P1 (admin Adm) and returns its keys.
    pub fn p1(&mut self) -> PoolKeys {
        let s = self.settings_p1();
        self.create(Who::Adm, &s).unwrap();
        self.pool_keys(Who::Adm, 1, self.usdc)
    }
    /// Creates P2 (admin Adm2) and returns its keys.
    pub fn p2(&mut self) -> PoolKeys {
        let s = self.settings_p2();
        self.create(Who::Adm2, &s).unwrap();
        let mut k = self.pool_keys(Who::Adm2, 2, self.usdc);
        k.att = Who::Att2;
        k.approvers = [Some(Who::MD), None];
        k
    }
    /// P1 settings changed by `f`, admin Adm, P1 attestor and approvers.
    pub fn pool_with(&mut self, f: impl FnOnce(&mut Settings)) -> PoolKeys {
        let mut s = self.settings_p1();
        f(&mut s);
        self.create(Who::Adm, &s).unwrap();
        self.pool_keys(Who::Adm, s.pool_id, self.usdc)
    }

    // ---------- instruction builders (explicit accounts, for adversarial cases) ----------

    #[allow(clippy::too_many_arguments)]
    pub fn ix_deposit(
        &self,
        investor: Pubkey,
        pool: Pubkey,
        usdc_mint: Pubkey,
        share_mint: Pubkey,
        vault: Pubkey,
        investor_usdc: Pubkey,
        investor_shares: Pubkey,
        amount: u64,
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::Deposit { amount }.data(),
            attested_credit_pool::accounts::Deposit {
                investor,
                pool,
                usdc_mint,
                share_mint,
                vault,
                investor_usdc,
                investor_shares,
                token_program: anchor_spl::token::ID,
                associated_token_program: associated_token::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn ix_request(
        &self,
        borrower: Pubkey,
        pool: Pubkey,
        loan: Pubkey,
        evidence: Pubkey,
        nonce: u64,
        amount: u64,
        evidence_hash: [u8; 32],
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::RequestLoan { nonce, amount, evidence_hash }.data(),
            attested_credit_pool::accounts::RequestLoan {
                borrower,
                pool,
                loan,
                evidence,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn ix_attest(
        &self,
        attestor: Pubkey,
        pool: Pubkey,
        loan: Pubkey,
        collateral_value: u64,
        evidence_hash: [u8; 32],
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::AttestCollateral { collateral_value, evidence_hash }
                .data(),
            attested_credit_pool::accounts::AttestCollateral { attestor, pool, loan }
                .to_account_metas(None),
        )
    }

    pub fn ix_approve(&self, member: Pubkey, pool: Pubkey, loan: Pubkey) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::ApproveLoan {}.data(),
            attested_credit_pool::accounts::ApproveLoan { member, pool, loan }.to_account_metas(None),
        )
    }

    pub fn ix_draw(
        &self,
        borrower: Pubkey,
        pool: Pubkey,
        loan: Pubkey,
        usdc_mint: Pubkey,
        vault: Pubkey,
        borrower_usdc: Pubkey,
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::DrawLoan {}.data(),
            attested_credit_pool::accounts::DrawLoan {
                borrower,
                pool,
                loan,
                usdc_mint,
                vault,
                borrower_usdc,
                token_program: anchor_spl::token::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn ix_repay(
        &self,
        borrower: Pubkey,
        pool: Pubkey,
        loan: Pubkey,
        usdc_mint: Pubkey,
        vault: Pubkey,
        borrower_usdc: Pubkey,
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::RepayLoan {}.data(),
            attested_credit_pool::accounts::RepayLoan {
                borrower,
                pool,
                loan,
                usdc_mint,
                vault,
                borrower_usdc,
                token_program: anchor_spl::token::ID,
            }
            .to_account_metas(None),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ix_withdraw(
        &self,
        investor: Pubkey,
        pool: Pubkey,
        usdc_mint: Pubkey,
        share_mint: Pubkey,
        vault: Pubkey,
        investor_usdc: Pubkey,
        investor_shares: Pubkey,
        shares: u64,
    ) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::Withdraw { shares }.data(),
            attested_credit_pool::accounts::Withdraw {
                investor,
                pool,
                usdc_mint,
                share_mint,
                vault,
                investor_usdc,
                investor_shares,
                token_program: anchor_spl::token::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn ix_write_off(&self, admin: Pubkey, pool: Pubkey, loan: Pubkey) -> Instruction {
        Instruction::new_with_bytes(
            self.pid,
            &attested_credit_pool::instruction::WriteOffLoan {}.data(),
            attested_credit_pool::accounts::WriteOffLoan { admin, pool, loan }.to_account_metas(None),
        )
    }

    // ---------- actions (the signer's own accounts) ----------

    pub fn deposit(&mut self, p: &PoolKeys, who: Who, amount: u64) -> Res {
        let k = self.key(who);
        let ix = self.ix_deposit(
            k,
            p.pool,
            p.usdc,
            p.share_mint,
            p.vault,
            get_associated_token_address(&k, &p.usdc),
            get_associated_token_address(&k, &p.share_mint),
            amount,
        );
        self.send_ix(ix, who)
    }

    pub fn request(&mut self, p: &PoolKeys, who: Who, nonce: u64, amount: u64, hash: [u8; 32]) -> Res {
        let loan = self.loan_pda(p, who, nonce);
        let evidence = self.evidence_pda(p, &hash);
        let ix = self.ix_request(self.key(who), p.pool, loan, evidence, nonce, amount, hash);
        self.send_ix(ix, who)
    }

    pub fn attest(&mut self, p: &PoolKeys, who: Who, loan: Pubkey, value: u64, hash: [u8; 32]) -> Res {
        let ix = self.ix_attest(self.key(who), p.pool, loan, value, hash);
        self.send_ix(ix, who)
    }

    pub fn approve(&mut self, p: &PoolKeys, who: Who, loan: Pubkey) -> Res {
        let ix = self.ix_approve(self.key(who), p.pool, loan);
        self.send_ix(ix, who)
    }

    pub fn draw(&mut self, p: &PoolKeys, who: Who, loan: Pubkey) -> Res {
        let k = self.key(who);
        let ix = self.ix_draw(k, p.pool, loan, p.usdc, p.vault, get_associated_token_address(&k, &p.usdc));
        self.send_ix(ix, who)
    }

    pub fn repay(&mut self, p: &PoolKeys, who: Who, loan: Pubkey) -> Res {
        let k = self.key(who);
        let ix = self.ix_repay(k, p.pool, loan, p.usdc, p.vault, get_associated_token_address(&k, &p.usdc));
        self.send_ix(ix, who)
    }

    pub fn withdraw(&mut self, p: &PoolKeys, who: Who, shares: u64) -> Res {
        let k = self.key(who);
        let ix = self.ix_withdraw(
            k,
            p.pool,
            p.usdc,
            p.share_mint,
            p.vault,
            get_associated_token_address(&k, &p.usdc),
            get_associated_token_address(&k, &p.share_mint),
            shares,
        );
        self.send_ix(ix, who)
    }

    pub fn write_off(&mut self, p: &PoolKeys, who: Who, loan: Pubkey) -> Res {
        let ix = self.ix_write_off(self.key(who), p.pool, loan);
        self.send_ix(ix, who)
    }

    /// USDC reaching the vault outside the program (mint straight into it).
    pub fn donate(&mut self, p: &PoolKeys, amount: u64) {
        let (auth, usdc, vault) = (self.mint_auth.insecure_clone(), p.usdc, p.vault);
        MintTo::new(&mut self.svm, &auth, &usdc, &vault, amount).send().unwrap();
        self.svm.expire_blockhash();
    }

    /// A second classic SPL Token mint (6 decimals) with ATAs and 1,000,000 tokens for every wallet.
    pub fn fake_mint(&mut self) -> Pubkey {
        let auth = self.mint_auth.insecure_clone();
        let mint = CreateMint::new(&mut self.svm, &auth).decimals(6).send().unwrap();
        for i in 0..self.keys.len() {
            let owner = self.keys[i].pubkey();
            let ata = CreateAssociatedTokenAccount::new(&mut self.svm, &auth, &mint)
                .owner(&owner)
                .send()
                .unwrap();
            MintTo::new(&mut self.svm, &auth, &mint, &ata, START_USDC).send().unwrap();
        }
        mint
    }

    /// A Token-2022 mint (no extensions, 6 decimals), written straight into the bank.
    pub fn token2022_mint(&mut self) -> Pubkey {
        let mint = Keypair::new().pubkey();
        let mut data = vec![0u8; 82];
        data[0] = 1; // mint_authority: COption::Some
        data[4..36].copy_from_slice(self.mint_auth.pubkey().as_ref());
        // supply 0 (bytes 36..44)
        data[44] = 6; // decimals
        data[45] = 1; // is_initialized
        // freeze_authority: COption::None (bytes 46..82 stay 0)
        let lamports = self.svm.minimum_balance_for_rent_exemption(82);
        self.svm
            .set_account(
                mint,
                solana_account::Account { lamports, data, owner: TOKEN_2022_ID, executable: false, rent_epoch: 0 },
            )
            .unwrap();
        mint
    }

    // ---------- loan scenarios (unwrap every step) ----------

    /// Requested loan with hash `ev(bor, nonce)`.
    pub fn requested(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64) -> Pubkey {
        let h = self.ev(bor, nonce);
        self.request(p, bor, nonce, amount, h).unwrap();
        self.loan_pda(p, bor, nonce)
    }
    pub fn attested(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64, collateral: u64) -> Pubkey {
        let loan = self.requested(p, bor, nonce, amount);
        let h = self.ev(bor, nonce);
        self.attest(p, p.att, loan, collateral, h).unwrap();
        loan
    }
    pub fn approved(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64, collateral: u64) -> Pubkey {
        let loan = self.attested(p, bor, nonce, amount, collateral);
        for m in p.approvers.iter().flatten() {
            self.approve(p, *m, loan).unwrap();
        }
        loan
    }
    pub fn drawn(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64, collateral: u64) -> Pubkey {
        let loan = self.approved(p, bor, nonce, amount, collateral);
        self.draw(p, bor, loan).unwrap();
        loan
    }
    pub fn repaid(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64, collateral: u64) -> Pubkey {
        let loan = self.drawn(p, bor, nonce, amount, collateral);
        self.repay(p, bor, loan).unwrap();
        loan
    }
    /// Drawn, clock moved to due_at + 1, written off by the pool's admin.
    pub fn written_off(&mut self, p: &PoolKeys, bor: Who, nonce: u64, amount: u64, collateral: u64) -> Pubkey {
        let loan = self.drawn(p, bor, nonce, amount, collateral);
        let due = self.loan_state(&loan).due_at;
        self.set_time(due + 1);
        self.write_off(p, p.adm, loan).unwrap();
        loan
    }

    // ---------- readers ----------

    pub fn exists(&self, addr: &Pubkey) -> bool {
        self.svm.get_account(addr).map(|a| a.lamports > 0).unwrap_or(false)
    }
    pub fn data(&self, addr: &Pubkey) -> Vec<u8> {
        self.svm.get_account(addr).map(|a| a.data).unwrap_or_default()
    }
    pub fn pool_state(&self, p: &PoolKeys) -> Pool {
        let acc = self.svm.get_account(&p.pool).expect("pool account missing");
        Pool::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn loan_state(&self, loan: &Pubkey) -> Loan {
        let acc = self.svm.get_account(loan).expect("loan account missing");
        Loan::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn evidence_state(&self, addr: &Pubkey) -> EvidenceRecord {
        let acc = self.svm.get_account(addr).expect("evidence account missing");
        EvidenceRecord::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn token_state(&self, addr: &Pubkey) -> TokenAccount {
        get_spl_account::<TokenAccount>(&self.svm, addr).unwrap()
    }
    pub fn mint_state(&self, addr: &Pubkey) -> Mint {
        get_spl_account::<Mint>(&self.svm, addr).unwrap()
    }
    pub fn bal(&self, ata: &Pubkey) -> u64 {
        get_spl_account::<TokenAccount>(&self.svm, ata).map(|a| a.amount).unwrap_or(0)
    }
    pub fn usdc_of(&self, who: Who) -> u64 {
        self.bal(&self.usdc_ata(who))
    }
    pub fn shares_of(&self, p: &PoolKeys, who: Who) -> u64 {
        self.bal(&self.share_ata(p, who))
    }
    pub fn supply(&self, p: &PoolKeys) -> u64 {
        get_spl_account::<Mint>(&self.svm, &p.share_mint).map(|m| m.supply).unwrap_or(0)
    }
    pub fn vault_bal(&self, p: &PoolKeys) -> u64 {
        self.bal(&p.vault)
    }
    /// V = recorded idle + outstanding.
    pub fn value(&self, p: &PoolKeys) -> u64 {
        let s = self.pool_state(p);
        s.idle_usdc + s.total_outstanding
    }
}

/// The transaction failed with `Custom(code)` (6000+ program errors, 3007 Anchor owner check,
/// 0 System AccountAlreadyInUse).
pub fn assert_err(res: Res, code: u32) {
    let err = res.expect_err("transaction should have failed");
    assert!(
        err.contains(&format!("Custom({code})")),
        "expected Custom({code}), got:\n{err}"
    );
}

/// Share value never fell: v_new / s_new >= v_old / s_old, compared without division.
pub fn price_not_lower(v_old: u64, s_old: u64, v_new: u64, s_new: u64) -> bool {
    (v_new as u128) * (s_old as u128) >= (v_old as u128) * (s_new as u128)
}
