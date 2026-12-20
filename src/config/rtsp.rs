pub fn encode_rtsp_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_auth_rtsp_url(url: &str, username: &str, password: &str) -> String {
    let trimmed_user = username.trim();
    for scheme in ["rtsp://", "rtsps://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let authority = rest.split(['/', '?']).next().unwrap_or(rest);
            if authority.contains('@') || trimmed_user.is_empty() {
                return url.to_string();
            }
            let encoded_user = encode_rtsp_userinfo(trimmed_user);
            if password.is_empty() {
                return format!("{}{}@{}", scheme, encoded_user, rest);
            }
            let encoded_pass = encode_rtsp_userinfo(password);
            return format!("{}{}:{}@{}", scheme, encoded_user, encoded_pass, rest);
        }
    }
    url.to_string()
}

pub fn mask_rtsp_url(url: &str) -> String {
    for scheme in ["rtsp://", "rtsps://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let auth_end = rest.find(['/', '?']).unwrap_or(rest.len());
            let authority = &rest[..auth_end];
            if let Some(at_idx) = authority.rfind('@') {
                return format!("{}***:***@{}", scheme, &rest[at_idx + 1..]);
            }
            return url.to_string();
        }
    }
    url.to_string()
}

