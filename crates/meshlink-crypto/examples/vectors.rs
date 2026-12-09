//! Prints the cross-language test vectors used by the Swift tests.
//!
//! Run with: cargo run -p meshlink-crypto --example vectors

use meshlink_crypto::{derive_session, Sealer};

fn main() {
    let key = [7_u8; 32];
    let mut sealer = Sealer::new(&key, b"control");
    let packet = sealer.seal(b"hello").expect("seal");
    println!("sealed_hex={}", hex::encode(&packet));

    let session = derive_session(&[3_u8; 32], b"transcript");
    println!("sas={}", session.sas);
    println!("k_ctrl_c2s={}", hex::encode(session.control_c2s));
}
