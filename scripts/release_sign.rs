use ring::{
    rand::SystemRandom,
    signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey},
};
use std::{fs, io::Write, path::PathBuf};
fn main() {
    let mut args = std::env::args_os().skip(1);
    let op = args.next().expect("operation");
    let path = PathBuf::from(args.next().expect("key path"));
    if op == "generate" {
        let k = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        fs::File::create_new(&path)
            .unwrap()
            .write_all(k.as_ref())
            .unwrap();
    }
    let k = Ed25519KeyPair::from_pkcs8(&fs::read(path).unwrap()).expect("invalid PKCS8");
    let public = k.public_key().as_ref();
    if op == "sign" || op == "verify" {
        let file = PathBuf::from(args.next().expect("manifest"));
        let bytes = fs::read(&file).unwrap();
        let sig = file.with_extension("json.sig");
        if op == "sign" {
            fs::write(&sig, k.sign(&bytes).as_ref()).unwrap();
        }
        UnparsedPublicKey::new(&ED25519, public)
            .verify(&bytes, &fs::read(sig).unwrap())
            .expect("invalid signature");
    }
    for b in public {
        print!("{b:02x}")
    }
    println!();
}
