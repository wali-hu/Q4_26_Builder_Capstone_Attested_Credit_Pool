//! Test world for the Private Credit Pool spec tests (docs/SPEC-v2.md): LiteSVM with the Ed25519
//! precompile, Poseidon and Merkle trees computed host-side (same circomlib parameters as the
//! syscall), and Groth16 proofs made by `node zk/scripts/prove.mjs` (cached by input).
#![allow(dead_code)]

pub use anchor_lang::prelude::{Clock, Pubkey};
use anchor_lang::{
    prelude::pubkey,
    solana_program::{
        instruction::{AccountMeta, Instruction},
        system_program,
    },
    AccountDeserialize, AnchorDeserialize, AnchorSerialize, Discriminator, InstructionData,
    ToAccountMetas,
};
use anchor_spl::associated_token;
pub use anchor_spl::associated_token::get_associated_token_address;
use base64::Engine;
use litesvm::LiteSVM;
pub use litesvm_token::spl_token::state::{Account as TokenAccount};
use litesvm_token::{get_spl_account, CreateAssociatedTokenAccount, CreateMint, MintTo};
pub use private_credit_pool::{constants::*, events::*, state::*};
pub use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
pub use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Mutex,
};

pub const USDC: u64 = 1_000_000;
pub const DAY: i64 = 86_400;
pub const T0: i64 = 1_800_000_000;
pub const START_USDC: u64 = 1_000_000 * USDC;
pub const TOKEN_2022_ID: Pubkey = pubkey!("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");
pub const ED25519_ID: Pubkey = pubkey!("Ed25519SigVerify111111111111111111111111111");
pub const CB_ID: Pubkey = pubkey!("ComputeBudget111111111111111111111111111111");
pub const IX_SYSVAR: Pubkey = pubkey!("Sysvar1nstructions1111111111111111111111111");

/// BN254 scalar field modulus r, big-endian.
pub const R: [u8; 32] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d, 0x28,
    0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

pub fn u(x: u64) -> u64 {
    x * USDC
}

pub type Res = Result<Out, String>;

/// What a successful transaction left behind.
#[derive(Clone, Debug, Default)]
pub struct Out {
    pub logs: Vec<String>,
    pub cu: u64,
    /// Serialized signed transaction.
    pub tx: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Adm,
    Adm2,
    Rel,
    Att,
    Att2,
    Inv,
    Inv2,
    /// Borrower wallets: never used to draw; only for "not linked" checks and wrong-signer cases.
    Bor1,
    Bor2,
    X,
    Aud,
    Aud2,
    /// Fresh one-time payout addresses (token account created, no SOL).
    A1,
    A2,
    /// Fresh withdraw recipients.
    Rcp,
    Rcp2,
}
pub const ALL: [Who; 16] = [
    Who::Adm,
    Who::Adm2,
    Who::Rel,
    Who::Att,
    Who::Att2,
    Who::Inv,
    Who::Inv2,
    Who::Bor1,
    Who::Bor2,
    Who::X,
    Who::Aud,
    Who::Aud2,
    Who::A1,
    Who::A2,
    Who::Rcp,
    Who::Rcp2,
];
const FRESH: [Who; 4] = [Who::A1, Who::A2, Who::Rcp, Who::Rcp2];

// ---------------------------------------------------------------- field, hashes, trees

pub fn fe(x: u64) -> [u8; 32] {
    let mut o = [0u8; 32];
    o[24..].copy_from_slice(&x.to_be_bytes());
    o
}

/// a + b mod 2^256, big-endian.
pub fn add_be(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    let mut o = [0u8; 32];
    let mut carry = 0u16;
    for i in (0..32).rev() {
        let s = a[i] as u16 + b[i] as u16 + carry;
        o[i] = s as u8;
        carry = s >> 8;
    }
    o
}

/// Poseidon (circomlib parameters), big-endian field elements.
pub fn h(xs: &[[u8; 32]]) -> [u8; 32] {
    let refs: Vec<&[u8]> = xs.iter().map(|x| x.as_slice()).collect();
    #[allow(deprecated)]
    solana_poseidon::hashv(solana_poseidon::Parameters::Bn254X5, solana_poseidon::Endianness::BigEndian, &refs)
        .expect("poseidon input below r")
        .to_bytes()
}

pub fn sha(parts: &[&[u8]]) -> [u8; 32] {
    solana_sha256_hasher::hashv(parts).to_bytes()
}

/// Deterministic secret below r (first byte cleared).
pub fn secret(tag: &str, i: u64) -> [u8; 32] {
    let mut s = sha(&[tag.as_bytes(), &i.to_le_bytes()]);
    s[0] = 0;
    s
}

pub fn hex(x: &[u8]) -> String {
    let mut s = String::from("0x");
    for b in x {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// SHA-256 with the first byte set to 0 (docs/SPEC-v2.md 2.3).
pub fn ctx_hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut o = sha(parts);
    o[0] = 0;
    o
}
pub fn draw_ctx(pool: &Pubkey, recipient_usdc: &Pubkey) -> [u8; 32] {
    ctx_hash(&[DRAW_DOMAIN, pool.as_ref(), recipient_usdc.as_ref()])
}
pub fn withdraw_ctx(pool: &Pubkey, recipient_usdc: &Pubkey, fee_usdc: &Pubkey, fee: u64) -> [u8; 32] {
    ctx_hash(&[WITHDRAW_DOMAIN, pool.as_ref(), recipient_usdc.as_ref(), fee_usdc.as_ref(), &fee.to_le_bytes()])
}

pub fn zeros(depth: usize) -> Vec<[u8; 32]> {
    let mut z = vec![[0u8; 32]];
    for i in 0..depth {
        let n = h(&[z[i], z[i]]);
        z.push(n);
    }
    z
}

/// Append-only Poseidon Merkle tree mirror (zero leaf = 0).
#[derive(Clone, Debug)]
pub struct Tree {
    pub depth: usize,
    pub leaves: Vec<[u8; 32]>,
    zeros: Vec<[u8; 32]>,
}

impl Tree {
    pub fn new(depth: usize) -> Tree {
        Tree { depth, leaves: vec![], zeros: zeros(depth) }
    }
    fn layers(&self, n: usize) -> Vec<Vec<[u8; 32]>> {
        let mut layers = vec![self.leaves[..n].to_vec()];
        for lvl in 0..self.depth {
            let cur = &layers[lvl];
            let mut next = vec![];
            for i in (0..cur.len()).step_by(2) {
                let r = if i + 1 < cur.len() { cur[i + 1] } else { self.zeros[lvl] };
                next.push(h(&[cur[i], r]));
            }
            layers.push(next);
        }
        layers
    }
    /// Root after the first `n` leaves.
    pub fn root_at(&self, n: usize) -> [u8; 32] {
        if n == 0 {
            return self.zeros[self.depth];
        }
        self.layers(n)[self.depth][0]
    }
    pub fn root(&self) -> [u8; 32] {
        self.root_at(self.leaves.len())
    }
    /// Sibling path and index bits (0 = we are left) for leaf `idx` in the full current tree.
    pub fn path(&self, idx: usize) -> (Vec<[u8; 32]>, Vec<u8>) {
        let layers = self.layers(self.leaves.len());
        let mut sib = vec![];
        let mut bits = vec![];
        let mut i = idx;
        for lvl in 0..self.depth {
            let s = i ^ 1;
            sib.push(if s < layers[lvl].len() { layers[lvl][s] } else { self.zeros[lvl] });
            bits.push((i & 1) as u8);
            i >>= 1;
        }
        (sib, bits)
    }
}

// ---------------------------------------------------------------- node helpers

static NODE_LOCK: Mutex<()> = Mutex::new(());

pub fn repo_root() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/../..").to_string()
}

/// Runs `node <script> <args>` from the repo root with `stdin` as input; returns stdout.
/// One node process at a time (memory).
pub fn node(script: &str, args: &[&str], stdin: &str) -> String {
    let _g = NODE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut child = Command::new("node")
        .arg(script)
        .args(args)
        .current_dir(repo_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node not found");
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "node {script} {args:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn bytes_of(v: &serde_json::Value) -> Vec<u8> {
    v.as_array().expect("byte array").iter().map(|x| x.as_u64().unwrap() as u8).collect()
}

/// Groth16 proof for `circuit` ("draw" or "withdraw") from a snarkjs input object.
pub fn prove(circuit: &str, input: &serde_json::Value) -> Groth16Proof {
    let out = node("zk/scripts/prove.mjs", &[circuit], &input.to_string());
    let v: serde_json::Value = serde_json::from_str(&out).expect("prover output");
    Groth16Proof {
        a: bytes_of(&v["a"]).try_into().unwrap(),
        b: bytes_of(&v["b"]).try_into().unwrap(),
        c: bytes_of(&v["c"]).try_into().unwrap(),
    }
}

/// nacl.box encryption of a JSON plaintext to an x25519 public key (zk/scripts/notecrypt.mjs).
pub fn encrypt_note(viewing_pub: &[u8; 32], plaintext: &serde_json::Value) -> Vec<u8> {
    let out = node("zk/scripts/notecrypt.mjs", &["encrypt", &hex(viewing_pub)], &plaintext.to_string());
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    bytes_of(&v["blob"])
}

/// x25519 public key of a 32-byte secret (zk/scripts/notecrypt.mjs).
pub fn x25519_pub(secret: &[u8; 32]) -> [u8; 32] {
    let out = node("zk/scripts/notecrypt.mjs", &["pubkey", &hex(secret)], "");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    bytes_of(&v["pubkey"]).try_into().unwrap()
}

// ---------------------------------------------------------------- pools, notes, loans

/// Fund viewing key secret and auditor x25519 secrets (deterministic).
pub fn viewing_secret() -> [u8; 32] {
    secret("viewing", 1)
}
pub fn auditor_secret(i: u64) -> [u8; 32] {
    secret("auditor", i)
}

#[derive(Clone, Debug)]
pub struct PoolRef {
    pub key: Pubkey,
    pub admin: Who,
    pub id: u64,
    pub tree: Pubkey,
    pub vault: Pubkey,
    pub mint: Pubkey,
    pub relayer: Who,
    pub attestor: Who,
    pub max_ltv: u16,
    pub viewing_pub: [u8; 32],
    /// KYC secrets k of the allowlisted borrowers; leaf i = H(k_i).
    pub kyc_secrets: Vec<[u8; 32]>,
    pub kyc: Tree,
    /// Mirror of the on-chain note tree.
    pub notes: Tree,
}

#[derive(Clone, Debug)]
pub struct Note {
    pub pool: Pubkey,
    pub shares: u64,
    pub n: [u8; 32],
    pub r: [u8; 32],
    pub inner: [u8; 32],
    pub commitment: [u8; 32],
    pub leaf_index: u32,
}

impl Note {
    pub fn nullifier_hash(&self) -> [u8; 32] {
        h(&[self.n])
    }
}

#[derive(Clone, Debug)]
pub struct DrawSpec {
    /// Index into the pool's KYC list (0 = B1, 1 = B2).
    pub borrower: usize,
    /// Use this k instead of the list's (for "not on the list" cases).
    pub k_override: Option<[u8; 32]>,
    pub collateral: u64,
    pub amount: u64,
    pub rate_bps: u16,
    /// Makes salts unique per draw.
    pub salt: u64,
    /// Override the attestation salt tag or the loan salt tag (default: `salt`).
    pub att_salt: Option<u64>,
    pub loan_salt: Option<u64>,
    pub recipient: Who,
    /// Defaults to now.
    pub issued_at: Option<i64>,
    /// Defaults to the pool's attestor.
    pub signer: Option<Who>,
}

impl Default for DrawSpec {
    fn default() -> Self {
        DrawSpec {
            borrower: 0,
            k_override: None,
            collateral: u(10_000),
            amount: u(6_000),
            rate_bps: 800,
            salt: 1,
            att_salt: None,
            loan_salt: None,
            recipient: Who::A1,
            issued_at: None,
            signer: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DrawArgs {
    pub proof: Groth16Proof,
    pub amount: u64,
    pub loan_commitment: [u8; 32],
    pub att_commitment: [u8; 32],
    /// 80-byte signed attestation message.
    pub msg: Vec<u8>,
    pub signer: Who,
    pub recipient_usdc: Pubkey,
    // private data, kept for privacy scans and loan notes
    pub k: [u8; 32],
    pub borrower_id: [u8; 32],
    pub collateral: u64,
    pub rate_bps: u16,
    pub att_salt: [u8; 32],
    pub loan_salt: [u8; 32],
}

#[derive(Clone, Debug)]
pub struct WSpec {
    pub w: u64,
    pub recipient: Who,
    /// Owner of the fee token account.
    pub fee_to: Who,
    pub fee: u64,
    /// Makes the change secrets unique.
    pub change_tag: u64,
    /// Root to prove against; defaults to the current mirror root.
    pub root_at: Option<usize>,
}

impl Default for WSpec {
    fn default() -> Self {
        WSpec { w: 0, recipient: Who::Rcp, fee_to: Who::Rel, fee: 0, change_tag: 1, root_at: None }
    }
}

#[derive(Clone, Debug)]
pub struct WArgs {
    pub proof: Groth16Proof,
    pub root: [u8; 32],
    pub nullifier_hash: [u8; 32],
    pub w: u64,
    pub change_commitment: [u8; 32],
    pub fee: u64,
    pub recipient_usdc: Pubkey,
    pub fee_usdc: Pubkey,
    pub encrypted_note: Vec<u8>,
    /// The change note (leaf index filled in after the withdraw lands).
    pub change: Note,
}

pub struct World {
    pub svm: LiteSVM,
    pub pid: Pubkey,
    pub keys: Vec<Keypair>,
    pub mint_auth: Keypair,
    pub usdc: Pubkey,
    pub counter: u64,
    /// Logs of every successful transaction, in order (what an indexer or auditor reads).
    pub history: Vec<Vec<String>>,
}

impl World {
    /// Program loaded, wallets funded (fresh addresses get only an empty USDC account), clock T0.
    pub fn new() -> World {
        let pid = private_credit_pool::id();
        let mut svm = LiteSVM::new();
        let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/private_credit_pool.so"));
        svm.add_program(pid, bytes).unwrap();
        let keys: Vec<Keypair> =
            ALL.iter().enumerate().map(|(i, _)| Keypair::new_from_array([i as u8 + 1; 32])).collect();
        let mint_auth = Keypair::new_from_array([0xAA; 32]);
        svm.airdrop(&mint_auth.pubkey(), 1_000_000_000_000).unwrap();
        let usdc = CreateMint::new(&mut svm, &mint_auth).decimals(6).send().unwrap();
        for (i, k) in keys.iter().enumerate() {
            let fresh = FRESH.contains(&ALL[i]);
            if !fresh {
                svm.airdrop(&k.pubkey(), 100_000_000_000).unwrap();
            }
            let ata =
                CreateAssociatedTokenAccount::new(&mut svm, &mint_auth, &usdc).owner(&k.pubkey()).send().unwrap();
            if !fresh {
                MintTo::new(&mut svm, &mint_auth, &usdc, &ata, START_USDC).send().unwrap();
            }
        }
        let mut w = World { svm, pid, keys, mint_auth, usdc, counter: 0, history: vec![] };
        w.set_time(T0);
        w
    }

    pub fn kp(&self, who: Who) -> Keypair {
        self.keys[who as usize].insecure_clone()
    }
    pub fn key(&self, who: Who) -> Pubkey {
        self.keys[who as usize].pubkey()
    }
    pub fn usdc_ata(&self, who: Who) -> Pubkey {
        get_associated_token_address(&self.key(who), &self.usdc)
    }
    pub fn next(&mut self) -> u64 {
        self.counter += 1;
        self.counter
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

    /// Signs with `payer` (fee payer) and every extra signer.
    pub fn send_with(&mut self, ixs: Vec<Instruction>, payer: Who, extra: &[Who]) -> Res {
        self.svm.expire_blockhash();
        let payer_kp = self.kp(payer);
        let mut signers = vec![payer_kp.insecure_clone()];
        for w in extra {
            signers.push(self.kp(*w));
        }
        let refs: Vec<&Keypair> = signers.iter().collect();
        let msg = Message::new_with_blockhash(&ixs, Some(&payer_kp.pubkey()), &self.svm.latest_blockhash());
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &refs).unwrap();
        let raw = bincode_tx(&tx);
        let res = self
            .svm
            .send_transaction(tx)
            .map(|m| Out { logs: m.logs, cu: m.compute_units_consumed, tx: raw })
            .map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")));
        if let Ok(o) = &res {
            self.history.push(o.logs.clone());
        }
        res
    }
    pub fn send(&mut self, ixs: Vec<Instruction>, payer: Who) -> Res {
        self.send_with(ixs, payer, &[])
    }
    pub fn send_ix(&mut self, ix: Instruction, payer: Who) -> Res {
        self.send(vec![ix], payer)
    }

    // ---------- addresses ----------

    pub fn pool_pda(&self, admin: &Pubkey, id: u64) -> Pubkey {
        Pubkey::find_program_address(&[POOL_SEED, admin.as_ref(), &id.to_le_bytes()], &self.pid).0
    }
    pub fn tree_pda(&self, pool: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[TREE_SEED, pool.as_ref()], &self.pid).0
    }
    pub fn loan_pda(&self, pool: &Pubkey, c: &[u8; 32]) -> Pubkey {
        Pubkey::find_program_address(&[LOAN_SEED, pool.as_ref(), c], &self.pid).0
    }
    pub fn att_pda(&self, pool: &Pubkey, c: &[u8; 32]) -> Pubkey {
        Pubkey::find_program_address(&[ATT_SEED, pool.as_ref(), c], &self.pid).0
    }
    pub fn nullifier_pda(&self, pool: &Pubkey, nh: &[u8; 32]) -> Pubkey {
        Pubkey::find_program_address(&[NULLIFIER_SEED, pool.as_ref(), nh], &self.pid).0
    }
    pub fn grant_pda(&self, pool: &Pubkey, auditor: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[GRANT_SEED, pool.as_ref(), auditor.as_ref()], &self.pid).0
    }
    pub fn audit_pda(&self, pool: &Pubkey, index: u32) -> Pubkey {
        Pubkey::find_program_address(&[AUDIT_SEED, pool.as_ref(), &index.to_le_bytes()], &self.pid).0
    }

    // ---------- pools ----------

    /// KYC list: B1 and B2 (secrets "kyc" 1 and 2).
    pub fn kyc_list() -> Vec<[u8; 32]> {
        vec![secret("kyc", 1), secret("kyc", 2)]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ix_create_pool(
        &self,
        admin: Who,
        id: u64,
        mint: Pubkey,
        relayer: Pubkey,
        viewing: [u8; 32],
        max_ltv_bps: u16,
        term: i64,
        age: i64,
    ) -> Instruction {
        let admin_k = self.key(admin);
        let pool = self.pool_pda(&admin_k, id);
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::CreatePool {
                admin: admin_k,
                usdc_mint: mint,
                pool,
                tree: self.tree_pda(&pool),
                vault: get_associated_token_address(&pool, &mint),
                token_program: anchor_spl::token::ID,
                associated_token_program: associated_token::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::CreatePool {
                pool_id: id,
                relayer,
                viewing_pubkey: viewing,
                max_ltv_bps,
                loan_term_secs: term,
                max_attestation_age_secs: age,
            }
            .data(),
        }
    }

    pub fn pool_ref(&self, admin: Who, id: u64, max_ltv: u16) -> PoolRef {
        let key = self.pool_pda(&self.key(admin), id);
        let kyc_secrets = Self::kyc_list();
        let mut kyc = Tree::new(KYC_DEPTH);
        for k in &kyc_secrets {
            kyc.leaves.push(h(&[*k]));
        }
        PoolRef {
            key,
            admin,
            id,
            tree: self.tree_pda(&key),
            vault: get_associated_token_address(&key, &self.usdc),
            mint: self.usdc,
            relayer: Who::Rel,
            attestor: Who::Att,
            max_ltv,
            viewing_pub: x25519_pub(&viewing_secret()),
            kyc_secrets,
            kyc,
            notes: Tree::new(TREE_DEPTH),
        }
    }

    /// Creates a pool (relayer Rel, viewing key W, term 90 d, age 30 d) without KYC root or attestor.
    pub fn create_bare(&mut self, admin: Who, id: u64, max_ltv: u16) -> PoolRef {
        let p = self.pool_ref(admin, id, max_ltv);
        let ix = self.ix_create_pool(admin, id, self.usdc, self.key(Who::Rel), p.viewing_pub, max_ltv, 90 * DAY, 30 * DAY);
        self.send_ix(ix, admin).expect("create_pool");
        p
    }

    /// Q1: admin Adm, id 1, LTV 6,000, KYC root of [B1, B2], attestor Att.
    pub fn q1(&mut self) -> PoolRef {
        self.pool_full(Who::Adm, 1, 6_000)
    }
    /// Q2: same admin, id 2, same KYC root, LTV and attestor as Q1.
    pub fn q2(&mut self) -> PoolRef {
        self.pool_full(Who::Adm, 2, 6_000)
    }
    pub fn pool_full(&mut self, admin: Who, id: u64, max_ltv: u16) -> PoolRef {
        let p = self.create_bare(admin, id, max_ltv);
        let root = p.kyc.root();
        self.set_kyc_root(&p, admin, root).expect("set_kyc_root");
        let att = self.key(Who::Att);
        self.set_attestor(&p, admin, att).expect("set_attestor");
        p
    }

    pub fn ix_admin(&self, p: &PoolRef, signer: Who, data: Vec<u8>) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::AdminOnly { admin: self.key(signer), pool: p.key }
                .to_account_metas(None),
            data,
        }
    }
    pub fn set_kyc_root(&mut self, p: &PoolRef, signer: Who, root: [u8; 32]) -> Res {
        let ix = self.ix_admin(p, signer, private_credit_pool::instruction::SetKycRoot { root }.data());
        self.send_ix(ix, signer)
    }
    pub fn set_attestor(&mut self, p: &PoolRef, signer: Who, attestor: Pubkey) -> Res {
        let ix = self.ix_admin(p, signer, private_credit_pool::instruction::SetAttestor { attestor }.data());
        self.send_ix(ix, signer)
    }

    // ---------- deposit ----------

    pub fn ix_deposit(&self, p: &PoolRef, who: Who, amount: u64, inner: [u8; 32], note: Vec<u8>) -> Instruction {
        self.ix_deposit_with(p, who, amount, inner, note, p.mint, p.vault)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ix_deposit_with(
        &self,
        p: &PoolRef,
        who: Who,
        amount: u64,
        inner: [u8; 32],
        note: Vec<u8>,
        mint: Pubkey,
        vault: Pubkey,
    ) -> Instruction {
        let expected = self.expected_shares(p, amount);
        self.ix_deposit_full(p, who, amount, inner, note, mint, vault, expected)
    }
    /// Shares the program will compute for `amount` now (REQ-112/113 formula); what a client puts in
    /// `expected_shares` (REQ-155). 0 when the pool has shares but no value (REQ-114 refuses that first).
    pub fn expected_shares(&self, p: &PoolRef, amount: u64) -> u64 {
        let s = self.pool_state(p);
        let v = s.idle_usdc as u128 + s.total_outstanding as u128;
        if s.total_shares == 0 { amount } else if v == 0 { 0 } else { ((amount as u128 * s.total_shares as u128) / v) as u64 }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ix_deposit_full(
        &self,
        p: &PoolRef,
        who: Who,
        amount: u64,
        inner: [u8; 32],
        note: Vec<u8>,
        mint: Pubkey,
        vault: Pubkey,
        expected_shares: u64,
    ) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::Deposit {
                investor: self.key(who),
                pool: p.key,
                tree: p.tree,
                usdc_mint: mint,
                vault,
                investor_usdc: get_associated_token_address(&self.key(who), &mint),
                token_program: anchor_spl::token::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::Deposit { amount, inner, encrypted_note: note, expected_shares }.data(),
        }
    }

    /// Deposits `amount`; on success adds the note to the mirror tree and returns it.
    pub fn deposit(&mut self, p: &mut PoolRef, who: Who, amount: u64) -> Result<Note, String> {
        let i = self.next();
        let (n, r) = (secret("n", i), secret("r", i));
        let inner = h(&[n, r]);
        let before = self.pool_state(p).total_shares;
        let ix = self.ix_deposit(p, who, amount, inner, vec![7u8; 64]);
        self.send_ix(ix, who)?;
        let shares = self.pool_state(p).total_shares - before;
        let commitment = h(&[fe(shares), inner]);
        let leaf_index = p.notes.leaves.len() as u32;
        p.notes.leaves.push(commitment);
        Ok(Note { pool: p.key, shares, n, r, inner, commitment, leaf_index })
    }

    /// Deposit that must succeed.
    pub fn deposited(&mut self, p: &mut PoolRef, who: Who, amount: u64) -> Note {
        self.deposit(p, who, amount).expect("deposit")
    }

    // ---------- draw ----------

    pub fn att_msg(pool: &Pubkey, att_commitment: &[u8; 32], issued_at: i64) -> Vec<u8> {
        let mut m = Vec::with_capacity(ATT_MSG_LEN);
        m.extend_from_slice(ATT_DOMAIN);
        m.extend_from_slice(pool.as_ref());
        m.extend_from_slice(att_commitment);
        m.extend_from_slice(&issued_at.to_le_bytes());
        m
    }

    /// Standard one-signature Ed25519 precompile instruction (offsets 16 / 48 / 112, indexes u16::MAX).
    pub fn ed_ix(&self, signer: Who, msg: &[u8]) -> Instruction {
        let kp = self.kp(signer);
        let sig = kp.sign_message(msg);
        let mut d = vec![1u8, 0];
        for v in [48u16, u16::MAX, 16, u16::MAX, 112, msg.len() as u16, u16::MAX] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(kp.pubkey().as_ref());
        d.extend_from_slice(sig.as_ref());
        d.extend_from_slice(msg);
        Instruction { program_id: ED25519_ID, accounts: vec![], data: d }
    }

    pub fn cu_ix(units: u32) -> Instruction {
        let mut d = vec![2u8];
        d.extend_from_slice(&units.to_le_bytes());
        Instruction { program_id: CB_ID, accounts: vec![], data: d }
    }

    /// Builds everything a draw needs, including the proof (KYC root and LTV read from the pool
    /// account now, recipient = `s.recipient`'s USDC account).
    pub fn make_draw(&mut self, p: &PoolRef, s: &DrawSpec) -> DrawArgs {
        let recipient_usdc = self.usdc_ata(s.recipient);
        self.make_draw_to(p, s, recipient_usdc)
    }

    pub fn make_draw_to(&mut self, p: &PoolRef, s: &DrawSpec, recipient_usdc: Pubkey) -> DrawArgs {
        let state = self.pool_state(p);
        let k = s.k_override.unwrap_or(p.kyc_secrets[s.borrower]);
        let borrower_id = h(&[k]);
        let att_salt = secret("att_salt", s.att_salt.unwrap_or(s.salt));
        let loan_salt = secret("loan_salt", s.loan_salt.unwrap_or(s.salt));
        let att_commitment = h(&[fe(s.collateral), borrower_id, att_salt]);
        let loan_commitment = h(&[fe(s.amount), borrower_id, fe(s.rate_bps as u64), loan_salt]);
        let issued_at = s.issued_at.unwrap_or(self.now());
        let msg = Self::att_msg(&p.key, &att_commitment, issued_at);
        let (path, bits) = p.kyc.path(s.borrower.min(p.kyc.leaves.len() - 1));
        let ctx = draw_ctx(&p.key, &recipient_usdc);
        let input = serde_json::json!({
            "kycRoot": hex(&state.kyc_root),
            "maxLtvBps": state.max_ltv_bps.to_string(),
            "loanAmount": s.amount.to_string(),
            "attCommitment": hex(&att_commitment),
            "loanCommitment": hex(&loan_commitment),
            "ctxHash": hex(&ctx),
            "k": hex(&k),
            "kycPath": path.iter().map(|x| hex(x)).collect::<Vec<_>>(),
            "kycIdx": bits.iter().map(|b| b.to_string()).collect::<Vec<_>>(),
            "collateralValue": s.collateral.to_string(),
            "attSalt": hex(&att_salt),
            "rateBps": s.rate_bps.to_string(),
            "loanSalt": hex(&loan_salt),
        });
        let proof = prove("draw", &input);
        DrawArgs {
            proof,
            amount: s.amount,
            loan_commitment,
            att_commitment,
            msg,
            signer: s.signer.unwrap_or(p.attestor),
            recipient_usdc,
            k,
            borrower_id,
            collateral: s.collateral,
            rate_bps: s.rate_bps,
            att_salt,
            loan_salt,
        }
    }

    pub fn ix_draw(&self, p: &PoolRef, a: &DrawArgs, relayer: Pubkey) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::DrawLoan {
                relayer,
                pool: p.key,
                loan: self.loan_pda(&p.key, &a.loan_commitment),
                attestation: self.att_pda(&p.key, &a.att_commitment),
                usdc_mint: p.mint,
                vault: p.vault,
                recipient_usdc: a.recipient_usdc,
                instructions: IX_SYSVAR,
                token_program: anchor_spl::token::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::DrawLoan {
                proof: a.proof.clone(),
                amount: a.amount,
                loan_commitment: a.loan_commitment,
                att_commitment: a.att_commitment,
            }
            .data(),
        }
    }

    /// [compute budget, Ed25519 attestation, draw] as in docs/SPEC-v2.md 2.6.
    pub fn draw_ixs(&self, p: &PoolRef, a: &DrawArgs) -> Vec<Instruction> {
        vec![Self::cu_ix(400_000), self.ed_ix(a.signer, &a.msg), self.ix_draw(p, a, self.key(p.relayer))]
    }

    pub fn send_draw(&mut self, p: &PoolRef, a: &DrawArgs) -> Res {
        let ixs = self.draw_ixs(p, a);
        let rel = p.relayer;
        self.send(ixs, rel)
    }

    /// A draw that must succeed.
    pub fn drawn(&mut self, p: &PoolRef, s: &DrawSpec) -> DrawArgs {
        let a = self.make_draw(p, s);
        self.send_draw(p, &a).expect("draw");
        a
    }

    pub fn ix_post_note(&self, p: &PoolRef, signer: Who, loan_commitment: &[u8; 32], note: Vec<u8>) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::PostLoanNote {
                relayer: self.key(signer),
                pool: p.key,
                loan: self.loan_pda(&p.key, loan_commitment),
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::PostLoanNote { encrypted_note: note }.data(),
        }
    }

    pub fn ix_repay(&self, pool: &Pubkey, loan: Pubkey, payer: Who, amount: u64) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::RepayLoan {
                payer: self.key(payer),
                pool: *pool,
                loan,
                usdc_mint: self.usdc,
                vault: get_associated_token_address(pool, &self.usdc),
                payer_usdc: self.usdc_ata(payer),
                token_program: anchor_spl::token::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::RepayLoan { amount }.data(),
        }
    }
    pub fn repay(&mut self, p: &PoolRef, loan_commitment: &[u8; 32], payer: Who, amount: u64) -> Res {
        let ix = self.ix_repay(&p.key, self.loan_pda(&p.key, loan_commitment), payer, amount);
        self.send_ix(ix, payer)
    }

    pub fn ix_write_off(&self, pool: &Pubkey, loan: Pubkey, signer: Who) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::WriteOffLoan { admin: self.key(signer), pool: *pool, loan }
                .to_account_metas(None),
            data: private_credit_pool::instruction::WriteOffLoan {}.data(),
        }
    }
    pub fn write_off(&mut self, p: &PoolRef, loan_commitment: &[u8; 32], signer: Who) -> Res {
        let ix = self.ix_write_off(&p.key, self.loan_pda(&p.key, loan_commitment), signer);
        self.send_ix(ix, signer)
    }

    // ---------- audit ----------

    pub fn ix_grant(&self, p: &PoolRef, signer: Who, auditor: Pubkey, x: [u8; 32], blob: Vec<u8>) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::GrantAuditor {
                admin: self.key(signer),
                pool: p.key,
                grant: self.grant_pda(&p.key, &auditor),
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::GrantAuditor {
                auditor,
                auditor_x25519: x,
                encrypted_viewing_key: blob,
            }
            .data(),
        }
    }

    pub fn ix_audit(&self, p: &PoolRef, auditor: Who, grant: Pubkey, report: [u8; 32]) -> Instruction {
        let idx = self.pool_state(p).audit_count;
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::RecordAudit {
                auditor: self.key(auditor),
                pool: p.key,
                tree: p.tree,
                grant,
                audit: self.audit_pda(&p.key, idx),
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::RecordAudit { report_hash: report }.data(),
        }
    }

    // ---------- withdraw ----------

    pub fn make_withdraw(&mut self, p: &PoolRef, note: &Note, s: &WSpec) -> WArgs {
        let recipient_usdc = self.usdc_ata(s.recipient);
        let fee_usdc = self.usdc_ata(s.fee_to);
        self.make_withdraw_to(p, note, s, recipient_usdc, fee_usdc)
    }

    pub fn make_withdraw_to(&mut self, p: &PoolRef, note: &Note, s: &WSpec, recipient_usdc: Pubkey, fee_usdc: Pubkey) -> WArgs {
        let n_leaves = s.root_at.unwrap_or(p.notes.leaves.len());
        let mut t = p.notes.clone();
        t.leaves.truncate(n_leaves);
        let root = t.root();
        let (path, bits) = t.path(note.leaf_index as usize);
        let (n2, r2) = (secret("n2", s.change_tag * 1000 + note.leaf_index as u64), secret("r2", s.change_tag * 1000 + note.leaf_index as u64));
        let inner2 = h(&[n2, r2]);
        let change_shares = note.shares.saturating_sub(s.w);
        let change_commitment = h(&[fe(change_shares), inner2]);
        let ctx = withdraw_ctx(&p.key, &recipient_usdc, &fee_usdc, s.fee);
        let input = serde_json::json!({
            "root": hex(&root),
            "nullifierHash": hex(&note.nullifier_hash()),
            "withdrawShares": s.w.to_string(),
            "changeCommitment": hex(&change_commitment),
            "ctxHash": hex(&ctx),
            "shares": note.shares.to_string(),
            "n": hex(&note.n),
            "r": hex(&note.r),
            "path": path.iter().map(|x| hex(x)).collect::<Vec<_>>(),
            "idx": bits.iter().map(|b| b.to_string()).collect::<Vec<_>>(),
            "n2": hex(&n2),
            "r2": hex(&r2),
        });
        let proof = prove("withdraw", &input);
        WArgs {
            proof,
            root,
            nullifier_hash: note.nullifier_hash(),
            w: s.w,
            change_commitment,
            fee: s.fee,
            recipient_usdc,
            fee_usdc,
            encrypted_note: vec![9u8; 64],
            change: Note {
                pool: p.key,
                shares: change_shares,
                n: n2,
                r: r2,
                inner: inner2,
                commitment: change_commitment,
                leaf_index: u32::MAX,
            },
        }
    }

    pub fn ix_withdraw(&self, p: &PoolRef, a: &WArgs, submitter: Pubkey) -> Instruction {
        Instruction {
            program_id: self.pid,
            accounts: private_credit_pool::accounts::Withdraw {
                submitter,
                pool: p.key,
                tree: p.tree,
                nullifier: self.nullifier_pda(&p.key, &a.nullifier_hash),
                usdc_mint: p.mint,
                vault: p.vault,
                recipient_usdc: a.recipient_usdc,
                fee_usdc: a.fee_usdc,
                token_program: anchor_spl::token::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: private_credit_pool::instruction::Withdraw {
                proof: a.proof.clone(),
                root: a.root,
                nullifier_hash: a.nullifier_hash,
                withdraw_shares: a.w,
                change_commitment: a.change_commitment,
                relayer_fee: a.fee,
                encrypted_note: a.encrypted_note.clone(),
            }
            .data(),
        }
    }

    pub fn withdraw_ixs(&self, p: &PoolRef, a: &WArgs, submitter: Who) -> Vec<Instruction> {
        vec![Self::cu_ix(400_000), self.ix_withdraw(p, a, self.key(submitter))]
    }

    /// Sends a withdraw; on success inserts the change note into the mirror and returns it.
    pub fn send_withdraw(&mut self, p: &mut PoolRef, a: &WArgs, submitter: Who) -> Result<(Note, Out), String> {
        let ixs = self.withdraw_ixs(p, a, submitter);
        let out = self.send(ixs, submitter)?;
        let mut change = a.change.clone();
        change.leaf_index = p.notes.leaves.len() as u32;
        p.notes.leaves.push(change.commitment);
        Ok((change, out))
    }

    /// A withdraw through the relayer that must succeed.
    pub fn withdrawn(&mut self, p: &mut PoolRef, note: &Note, s: &WSpec) -> Note {
        let a = self.make_withdraw(p, note, s);
        self.send_withdraw(p, &a, Who::Rel).expect("withdraw").0
    }

    // ---------- readers / writers ----------

    pub fn exists(&self, addr: &Pubkey) -> bool {
        self.svm.get_account(addr).map(|a| a.lamports > 0).unwrap_or(false)
    }
    pub fn data(&self, addr: &Pubkey) -> Vec<u8> {
        self.svm.get_account(addr).map(|a| a.data).unwrap_or_default()
    }
    pub fn pool_state(&self, p: &PoolRef) -> PrivatePool {
        let acc = self.svm.get_account(&p.key).expect("pool account missing");
        PrivatePool::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn set_pool_state(&mut self, p: &PoolRef, s: &PrivatePool) {
        let mut acc = self.svm.get_account(&p.key).unwrap();
        let mut data = PrivatePool::DISCRIMINATOR.to_vec();
        s.serialize(&mut data).unwrap();
        acc.data[..data.len()].copy_from_slice(&data);
        self.svm.set_account(p.key, acc).unwrap();
    }
    pub fn tree_state(&self, p: &PoolRef) -> NoteTree {
        let acc = self.svm.get_account(&p.tree).expect("tree account missing");
        *bytemuck::from_bytes::<NoteTree>(&acc.data[8..8 + core::mem::size_of::<NoteTree>()])
    }
    pub fn set_tree_state(&mut self, p: &PoolRef, t: &NoteTree) {
        let mut acc = self.svm.get_account(&p.tree).unwrap();
        acc.data[8..8 + core::mem::size_of::<NoteTree>()].copy_from_slice(bytemuck::bytes_of(t));
        self.svm.set_account(p.tree, acc).unwrap();
    }
    /// Current on-chain root.
    pub fn chain_root(&self, p: &PoolRef) -> [u8; 32] {
        let t = self.tree_state(p);
        t.roots[t.root_index as usize]
    }
    pub fn loan_state(&self, pool: &Pubkey, c: &[u8; 32]) -> LoanRecord {
        let acc = self.svm.get_account(&self.loan_pda(pool, c)).expect("loan account missing");
        LoanRecord::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn account<T: AccountDeserialize>(&self, addr: &Pubkey) -> T {
        let acc = self.svm.get_account(addr).expect("account missing");
        T::try_deserialize(&mut acc.data.as_slice()).unwrap()
    }
    pub fn bal(&self, ata: &Pubkey) -> u64 {
        get_spl_account::<TokenAccount>(&self.svm, ata).map(|a| a.amount).unwrap_or(0)
    }
    pub fn usdc_of(&self, who: Who) -> u64 {
        self.bal(&self.usdc_ata(who))
    }
    pub fn vault_bal(&self, p: &PoolRef) -> u64 {
        self.bal(&p.vault)
    }
    pub fn value(&self, p: &PoolRef) -> u64 {
        let s = self.pool_state(p);
        s.idle_usdc + s.total_outstanding
    }
    pub fn donate(&mut self, p: &PoolRef, amount: u64) {
        let (auth, usdc, vault) = (self.mint_auth.insecure_clone(), self.usdc, p.vault);
        MintTo::new(&mut self.svm, &auth, &usdc, &vault, amount).send().unwrap();
        self.svm.expire_blockhash();
    }
    /// Gives a fresh address SOL (so it can pay a fee) and USDC.
    pub fn fund(&mut self, who: Who, sol: u64, usdc: u64) {
        let k = self.key(who);
        self.svm.airdrop(&k, sol).unwrap();
        if usdc > 0 {
            let (auth, mint, ata) = (self.mint_auth.insecure_clone(), self.usdc, self.usdc_ata(who));
            MintTo::new(&mut self.svm, &auth, &mint, &ata, usdc).send().unwrap();
        }
        self.svm.expire_blockhash();
    }

    /// A second classic mint with a token account (1,000,000 tokens) for every wallet.
    pub fn other_mint(&mut self) -> Pubkey {
        let auth = self.mint_auth.insecure_clone();
        let mint = CreateMint::new(&mut self.svm, &auth).decimals(6).send().unwrap();
        for i in 0..self.keys.len() {
            let owner = self.keys[i].pubkey();
            let ata = CreateAssociatedTokenAccount::new(&mut self.svm, &auth, &mint).owner(&owner).send().unwrap();
            MintTo::new(&mut self.svm, &auth, &mint, &ata, START_USDC).send().unwrap();
        }
        mint
    }

    /// Token-2022 mint written straight into the bank (see v1 NOTES, 1 Dec).
    pub fn token2022_mint(&mut self) -> Pubkey {
        let mint = Keypair::new().pubkey();
        let mut data = vec![0u8; 82];
        data[0] = 1;
        data[4..36].copy_from_slice(self.mint_auth.pubkey().as_ref());
        data[44] = 6;
        data[45] = 1;
        let lamports = self.svm.minimum_balance_for_rent_exemption(82);
        self.svm
            .set_account(
                mint,
                solana_account::Account { lamports, data, owner: TOKEN_2022_ID, executable: false, rent_epoch: 0 },
            )
            .unwrap();
        mint
    }

    /// Every writable account of the instructions, read after the transaction (for privacy scans).
    pub fn writable_data(&self, ixs: &[Instruction]) -> Vec<u8> {
        let mut out = vec![];
        for ix in ixs {
            for m in &ix.accounts {
                if m.is_writable {
                    out.extend(self.data(&m.pubkey));
                }
            }
        }
        out
    }
}

fn bincode_tx(tx: &VersionedTransaction) -> Vec<u8> {
    let mut v = vec![tx.signatures.len() as u8];
    for s in &tx.signatures {
        v.extend_from_slice(s.as_ref());
    }
    v.extend(tx.message.serialize());
    v
}

/// Anchor events of type T in the logs ("Program data: <base64>").
pub fn events<T: AnchorDeserialize + Discriminator>(logs: &[String]) -> Vec<T> {
    let mut v = vec![];
    for l in logs {
        if let Some(b64) = l.strip_prefix("Program data: ") {
            let raw = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
            if raw.len() >= 8 && raw[..8] == *T::DISCRIMINATOR {
                v.push(T::deserialize(&mut &raw[8..]).unwrap());
            }
        }
    }
    v
}

/// The transaction failed with `Custom(code)`.
pub fn assert_err<T: std::fmt::Debug>(res: Result<T, String>, code: u32) {
    let err = res.expect_err("transaction should have failed");
    assert!(err.contains(&format!("Custom({code})")), "expected Custom({code}), got:\n{err}");
}

/// True if `needle` occurs in `hay`.
pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Share value never fell: v_new / s_new >= v_old / s_old.
pub fn price_not_lower(v_old: u64, s_old: u64, v_new: u64, s_new: u64) -> bool {
    (v_new as u128) * (s_old as u128) >= (v_old as u128) * (s_new as u128)
}

pub fn meta(k: Pubkey, writable: bool) -> AccountMeta {
    if writable {
        AccountMeta::new(k, false)
    } else {
        AccountMeta::new_readonly(k, false)
    }
}
