//! Spike measurements for docs/SPEC-v2.md "verified early". Run with --nocapture to see numbers.
use anchor_lang::{
    prelude::Pubkey,
    solana_program::{instruction::AccountMeta, instruction::Instruction, system_program},
    InstructionData, ToAccountMetas,
};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

const ED_ID: Pubkey = zk_probe::ED25519_ID;
const CB_ID: Pubkey = anchor_lang::prelude::pubkey!("ComputeBudget111111111111111111111111111111");

fn fixture() -> serde_json::Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../zk/probe/fixture.json");
    serde_json::from_str(&std::fs::read_to_string(p).expect("run zk/scripts/probe.mjs first")).unwrap()
}
fn arr<const N: usize>(v: &serde_json::Value) -> [u8; N] {
    let b: Vec<u8> = v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
    b.try_into().unwrap()
}

fn world() -> (LiteSVM, Keypair) {
    let mut svm = LiteSVM::new();
    let so = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/zk_probe.so");
    svm.add_program_from_file(zk_probe::ID, so).unwrap();
    let payer = Keypair::new();
    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    (svm, payer)
}

fn cu_limit(units: u32) -> Instruction {
    let mut d = vec![2u8];
    d.extend_from_slice(&units.to_le_bytes());
    Instruction { program_id: CB_ID, accounts: vec![], data: d }
}

/// Sends the instructions; returns (compute units of the whole tx, return data).
fn send(svm: &mut LiteSVM, payer: &Keypair, ixs: &[Instruction]) -> Result<(u64, Vec<u8>), String> {
    svm.expire_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[payer]).unwrap();
    svm.send_transaction(tx)
        .map(|m| (m.compute_units_consumed, m.return_data.data))
        .map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
}

fn verify_ix(payer: Pubkey, f: &serde_json::Value, inputs: [[u8; 32]; 6]) -> Instruction {
    Instruction {
        program_id: zk_probe::ID,
        accounts: zk_probe::accounts::Noop { signer: payer }.to_account_metas(None),
        data: zk_probe::instruction::Verify {
            proof_a: arr(&f["proof_a"]),
            proof_b: arr(&f["proof_b"]),
            proof_c: arr(&f["proof_c"]),
            inputs,
        }
        .data(),
    }
}

fn inputs(f: &serde_json::Value) -> [[u8; 32]; 6] {
    let v: Vec<[u8; 32]> = f["public_inputs"].as_array().unwrap().iter().map(arr::<32>).collect();
    v.try_into().unwrap()
}

#[test]
fn groth16_verify_cu_and_binding() {
    let f = fixture();
    let (mut svm, payer) = world();
    let (cu, _) = send(&mut svm, &payer, &[cu_limit(400_000), verify_ix(payer.pubkey(), &f, inputs(&f))])
        .expect("valid proof must verify");
    println!("MEASURED groth16 verify, 6 public inputs, whole tx: {cu} CU");

    // Change one public input: must fail (inputs are bound).
    let mut bad = inputs(&f);
    bad[1][31] ^= 1;
    assert!(send(&mut svm, &payer, &[cu_limit(400_000), verify_ix(payer.pubkey(), &f, bad)]).is_err());

    // Public input >= field modulus (input + r, same field element) must fail.
    let r: [u8; 32] = [
        0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d,
        0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
    ];
    let mut alias = inputs(&f);
    // input[1] = 7, so 7 + r is the same field element; big-endian add.
    let mut carry = 0u16;
    for i in (0..32).rev() {
        let s = alias[1][i] as u16 + r[i] as u16 + carry;
        alias[1][i] = s as u8;
        carry = s >> 8;
    }
    assert!(send(&mut svm, &payer, &[cu_limit(400_000), verify_ix(payer.pubkey(), &f, alias)]).is_err());
}

#[test]
fn poseidon_matches_circomlib_and_merkle_insert_cu() {
    let f = fixture();
    let (mut svm, payer) = world();
    let mut one = [0u8; 32];
    one[31] = 1;
    let mut two = [0u8; 32];
    two[31] = 2;
    let ix = Instruction {
        program_id: zk_probe::ID,
        accounts: zk_probe::accounts::Noop { signer: payer.pubkey() }.to_account_metas(None),
        data: zk_probe::instruction::Hash2 { a: one, b: two }.data(),
    };
    let (_, out) = send(&mut svm, &payer, &[ix]).unwrap();
    assert_eq!(out, arr::<32>(&f["poseidon_1_2"]).to_vec(), "syscall Poseidon != circomlibjs");

    let tree = Pubkey::find_program_address(&[b"tree"], &zk_probe::ID).0;
    let init = Instruction {
        program_id: zk_probe::ID,
        accounts: zk_probe::accounts::InitTree {
            payer: payer.pubkey(),
            tree,
            system_program: system_program::ID,
        }
        .to_account_metas(None),
        data: zk_probe::instruction::InitTree {}.data(),
    };
    let (cu_init, _) = send(&mut svm, &payer, &[cu_limit(400_000), init]).unwrap();
    println!("MEASURED init tree (20 Poseidon + create account): {cu_init} CU");
    let roots = f["roots_after_11_22_33"].as_array().unwrap();
    for (i, leaf) in [11u8, 22, 33].iter().enumerate() {
        let mut l = [0u8; 32];
        l[31] = *leaf;
        let ix = Instruction {
            program_id: zk_probe::ID,
            accounts: zk_probe::accounts::Insert { signer: payer.pubkey(), tree }.to_account_metas(None),
            data: zk_probe::instruction::Insert { leaf: l }.data(),
        };
        let (cu, root) = send(&mut svm, &payer, &[cu_limit(400_000), ix]).unwrap();
        assert_eq!(root, arr::<32>(&roots[i]).to_vec(), "on-chain root != circomlibjs root");
        println!("MEASURED insert #{i} depth 20 (zero-copy account, 30-root history): {cu} CU");
    }
}

fn ed_ix(signer: &Keypair, msg: &[u8]) -> Instruction {
    let sig = signer.sign_message(msg);
    let mut d = vec![1u8, 0];
    for v in [48u16, u16::MAX, 16, u16::MAX, 112, msg.len() as u16, u16::MAX] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(signer.pubkey().as_ref());
    d.extend_from_slice(sig.as_ref());
    d.extend_from_slice(msg);
    Instruction { program_id: ED_ID, accounts: vec![], data: d }
}

#[test]
fn ed25519_precompile_and_introspection() {
    let (mut svm, payer) = world();
    let att = Keypair::new();
    let msg = vec![7u8; 81];
    let check = |pk: [u8; 32], m: Vec<u8>| Instruction {
        program_id: zk_probe::ID,
        accounts: zk_probe::accounts::CheckEd {
            signer: payer.pubkey(),
            instructions: solana_instructions_sysvar::ID,
        }
        .to_account_metas(None),
        data: zk_probe::instruction::CheckEd { pubkey: pk, msg: m }.data(),
    };
    let pk = att.pubkey().to_bytes();
    let (cu, _) = send(&mut svm, &payer, &[ed_ix(&att, &msg), check(pk, msg.clone())]).unwrap();
    println!("MEASURED ed25519 precompile + introspection, whole tx: {cu} CU");

    // A bad signature must be refused by the precompile itself (LiteSVM runs it).
    let mut bad = ed_ix(&att, &msg);
    let last = bad.data.len() - 1;
    bad.data[last] ^= 1; // message changed after signing
    let e = send(&mut svm, &payer, &[bad, check(pk, msg.clone())]).unwrap_err();
    println!("bad signature -> {}", e.lines().next().unwrap());
    // Wrong expected pubkey refused by the program.
    assert!(send(&mut svm, &payer, &[ed_ix(&att, &msg), check([9u8; 32], msg.clone())]).is_err());
}

/// Size of a realistic legacy draw transaction (dummy keys, real field sizes).
#[test]
fn draw_transaction_size() {
    let relayer = Keypair::new();
    let att = Keypair::new();
    let k = || Pubkey::new_unique();
    let msg = vec![0u8; 8 + 32 + 32 + 8]; // domain, pool, attestation commitment, expiry
    for blob in [0usize, 190] {
        let mut data = vec![0u8; 8 + 256 + 8 + 32]; // disc, proof, amount, loan commitment
        if blob > 0 {
            data.extend_from_slice(&(blob as u32).to_le_bytes());
            data.extend(vec![0u8; blob]);
        }
        let accounts = vec![
            AccountMeta::new(relayer.pubkey(), true),
            AccountMeta::new(k(), false), // pool
            AccountMeta::new(k(), false), // loan record
            AccountMeta::new(k(), false), // attestation record
            AccountMeta::new(k(), false), // vault
            AccountMeta::new(k(), false), // recipient token account
            AccountMeta::new_readonly(k(), false), // usdc mint
            AccountMeta::new_readonly(k(), false), // token program
            AccountMeta::new_readonly(system_program::ID, false),
            AccountMeta::new_readonly(solana_instructions_sysvar::ID, false),
        ];
        let draw = Instruction { program_id: k(), accounts, data };
        let ixs = [cu_limit(400_000), ed_ix(&att, &msg), draw];
        let m = Message::new(&ixs, Some(&relayer.pubkey()));
        let size = 1 + 64 + VersionedMessage::Legacy(m).serialize().len();
        println!("MEASURED legacy draw tx size with {blob}-byte note blob: {size} bytes (limit 1232)");
    }
}
