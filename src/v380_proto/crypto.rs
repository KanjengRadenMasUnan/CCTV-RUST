use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;
use rand::RngCore;

pub fn encrypt_aes128_ecb(key_bytes: &[u8; 16], plaintext: &str) -> [u8; 16] {
    let key = GenericArray::from_slice(key_bytes);
    let cipher = Aes128::new(key);

    let mut block_bytes = [0u8; 16];
    let p_bytes = plaintext.as_bytes();
    let len = p_bytes.len().min(16);
    block_bytes[..len].copy_from_slice(&p_bytes[..len]);

    let block = GenericArray::from_mut_slice(&mut block_bytes);
    cipher.encrypt_block(block);
    block_bytes
}


pub fn generate_ascii_key() -> [u8; 16] {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut rng_bytes);
    let mut key = [0u8; 16];
    for (i, b) in rng_bytes.iter().enumerate() {
        key[i] = CHARSET[(*b as usize) % CHARSET.len()];
    }
    key
}

