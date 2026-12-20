use anyhow::{bail, Context, Result};

pub fn parse_hex(hex_str: &str) -> Result<Vec<u8>> {
    let cleaned: String = hex_str.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.len() % 2 != 0 {
        bail!("Panjang string hex harus genap");
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&cleaned[i..i + 2], 16)
                .with_context(|| format!("Byte hex tidak valid: {}", &cleaned[i..i + 2]))
        })
        .collect()
}
