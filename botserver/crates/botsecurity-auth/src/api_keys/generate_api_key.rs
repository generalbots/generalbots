use super::*;

pub(super) fn generate_api_key() -> (String, String) {
    let mut rng = rand::rng();

    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

    let random_part: String = (0..API_KEY_LENGTH)
        .map(|_| CHARSET[rng.random_range(0..CHARSET.len())] as char)
        .collect();

    let secret = format!("{API_KEY_PREFIX}{random_part}");
    let hash = hash_api_key(&secret);

    (secret, hash)
}
pub(super) fn hash_api_key(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());

    for _ in 0..API_KEY_HASH_ITERATIONS {
        let result = hasher.finalize_reset();
        hasher.update(result);
    }

    let result = hasher.finalize();
    hex::encode(result)
}
pub(super) fn extract_prefix(key: &str) -> String {
    let stripped = key.strip_prefix(API_KEY_PREFIX).unwrap_or(key);
    format!("{API_KEY_PREFIX}{}...", &stripped[..8.min(stripped.len())])
}
pub(super) fn matches_cidr(ip: &str, cidr: &str) -> bool {
    use std::net::Ipv4Addr;

    let Some((network, prefix)) = cidr.split_once('/') else {
        return false;
    };
    if !prefix.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let (Ok(address), Ok(network), Ok(bits)) = (
        ip.parse::<Ipv4Addr>(),
        network.parse::<Ipv4Addr>(),
        prefix.parse::<u32>(),
    ) else {
        return false;
    };
    // Counting shared high bits handles /0 and /32 without a full-width
    // shift. Larger prefixes can never match, even on equal addresses.
    (u32::from(address) ^ u32::from(network)).leading_zeros() >= bits
}

pub fn extract_api_key_from_header(header_value: &str) -> Option<&str> {
    if let Some(key) = header_value.strip_prefix("Bearer ") {
        return Some(key);
    }
    if let Some(key) = header_value.strip_prefix("bearer ") {
        return Some(key);
    }
    if let Some(key) = header_value.strip_prefix("ApiKey ") {
        return Some(key);
    }
    if let Some(key) = header_value.strip_prefix("api-key ") {
        return Some(key);
    }
    if header_value.starts_with(API_KEY_PREFIX) {
        return Some(header_value);
    }
    None
}
