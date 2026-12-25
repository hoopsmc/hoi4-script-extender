//! Our SHA-256 against another one, at every length around a block.
#![cfg(windows)]

use sha2::{Digest, Sha256};

#[test]
fn it_says_the_same_as_another_one() {
    let bytes: Vec<u8> = (0..70_000u32).map(|i| (i * 31 >> 3) as u8).collect();
    for length in (0..200).chain([4096, 69_999]) {
        let other: String = Sha256::digest(&bytes[..length]).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(winmm::sha256(&bytes[..length]), other, "{length}");
    }
}
