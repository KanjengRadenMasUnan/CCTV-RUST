use rand::RngCore;

fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let mut k = [0u32; 64];
    for (i, slot) in k.iter_mut().enumerate() {
        *slot = (((i + 1) as f64).sin().abs() * 4_294_967_296.0).floor() as u32;
    }
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (j, word) in m.iter_mut().enumerate() {
            let off = j * 4;
            *word =
                u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{:02x}", byte));
        }
    }
    out
}


fn parse_digest_params(header: &str) -> Option<Vec<(String, String)>> {
    let trimmed = header.trim();
    if trimmed.len() < 7 || !trimmed[..7].eq_ignore_ascii_case("digest ") {
        return None;
    }
    let mut chars = trimmed[7..].chars().peekable();
    let mut params = Vec::new();
    while chars.peek().is_some() {
        while chars
            .peek()
            .is_some_and(|c| c.is_whitespace() || *c == ',')
        {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' || c.is_whitespace() {
                break;
            }
            key.push(c);
            chars.next();
        }
        if key.is_empty() {
            break;
        }
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.peek() != Some(&'=') {
            continue;
        }
        chars.next();
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(esc) = chars.next() {
                        val.push(esc);
                    }
                } else if c == '"' {
                    break;
                } else {
                    val.push(c);
                }
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                val.push(c);
                chars.next();
            }
            val = val.trim().to_string();
        }
        params.push((key.to_lowercase(), val));
    }
    Some(params)
}

fn escape_digest_val(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}


pub fn build_digest_header(
    challenge: &str,
    method: &str,
    uri: &str,
    username: &str,
    password: &str,
) -> Option<String> {
    let params = parse_digest_params(challenge)?;
    let get = |k: &str| {
        params
            .iter()
            .find(|(pk, _)| pk == k)
            .map(|(_, v)| v.as_str())
    };
    let realm = get("realm")?;
    let nonce = get("nonce")?;
    let algorithm = get("algorithm").unwrap_or("MD5");
    let qop_raw = get("qop");
    let opaque = get("opaque");

    let mut cnonce_bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut cnonce_bytes);
    let mut cnonce = String::with_capacity(16);
    for b in cnonce_bytes {
        cnonce.push_str(&format!("{:02x}", b));
    }

    let base_ha1 = md5_hex(format!("{}:{}:{}", username, realm, password).as_bytes());
    let ha1 = if algorithm.eq_ignore_ascii_case("MD5-sess") {
        md5_hex(format!("{}:{}:{}", base_ha1, nonce, cnonce).as_bytes())
    } else {
        base_ha1
    };
    let ha2 = md5_hex(format!("{}:{}", method, uri).as_bytes());

    let use_qop_auth = qop_raw.is_some_and(|q| {
        q.split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("auth"))
    });
    let nc = "00000001";
    let response = if use_qop_auth {
        md5_hex(format!("{}:{}:{}:{}:auth:{}", ha1, nonce, nc, cnonce, ha2).as_bytes())
    } else {
        md5_hex(format!("{}:{}:{}", ha1, nonce, ha2).as_bytes())
    };

    let mut header = format!(
        r#"Digest username="{}", realm="{}", nonce="{}", uri="{}", response="{}""#,
        escape_digest_val(username),
        escape_digest_val(realm),
        escape_digest_val(nonce),
        escape_digest_val(uri),
        response
    );
    if !algorithm.is_empty() {
        header.push_str(&format!(", algorithm={}", algorithm));
    }
    if let Some(op) = opaque {
        header.push_str(&format!(r#", opaque="{}""#, escape_digest_val(op)));
    }
    if use_qop_auth {
        header.push_str(&format!(r#", qop=auth, nc={}, cnonce="{}""#, nc, cnonce));
    }
    Some(header)
}

