//! Release helper (not shipped): generate the update key pair and sign manifests.
//!
//!   sign keygen <private-key-path>
//!   sign manifest <private-key-path> <exe> <version> <url> <notes> <out.json>
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let b64 = base64::engine::general_purpose::STANDARD;
    match args.get(1).map(String::as_str) {
        Some("keygen") => {
            let path = std::path::Path::new(args.get(2).expect("private key path"));
            if path.exists() {
                panic!("{} already exists; refusing to overwrite", path.display());
            }
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).expect("os random");
            let sk = SigningKey::from_bytes(&seed);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).unwrap();
            }
            std::fs::write(path, b64.encode(seed)).unwrap();
            println!("{}", b64.encode(sk.verifying_key().to_bytes()));
        }
        Some("manifest") => {
            let seed: [u8; 32] = b64
                .decode(std::fs::read_to_string(&args[2]).unwrap().trim())
                .unwrap()
                .try_into()
                .unwrap();
            let sk = SigningKey::from_bytes(&seed);
            let bytes = std::fs::read(&args[3]).unwrap();
            let sha = hex::encode(Sha256::digest(&bytes));
            let version = &args[4];
            let msg = format!("susuan-connect|{version}|{sha}");
            let sig = b64.encode(sk.sign(msg.as_bytes()).to_bytes());
            let manifest = serde_json::json!({
                "version": version,
                "notes": args[6],
                "url": args[5],
                "sha256": sha,
                "signature": sig,
            });
            std::fs::write(&args[7], serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
            println!("{sha}");
        }
        _ => eprintln!("usage: sign keygen <key> | sign manifest <key> <exe> <version> <url> <notes> <out>"),
    }
}
