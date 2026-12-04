use aes_gcm::{
  aead::{generic_array::GenericArray, Aead, KeyInit, Payload},
  Aes256Gcm, Nonce,
};
use hkdf::Hkdf;
use ml_kem::{
  kem::{Ciphertext, Decapsulate, Encapsulate},
  DecapsulationKey, MlKem768, Seed,
};
use rand::Rng;
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const AT_REST_MAGIC: &[u8; 4] = b"IBPQ";
pub const MLKEM768_CIPHERTEXT_LEN: usize = 1088;
pub const AT_REST_NONCE_LEN: usize = 12;
pub const AT_REST_HEADER_LEN: usize = 4 + 2 + MLKEM768_CIPHERTEXT_LEN + AT_REST_NONCE_LEN;
const AT_REST_HKDF_INFO_PREFIX: &[u8] = b"is-by-dm-at-rest-v2";

pub struct ServerMlKemKeys {
  pub active_version: u16,
  pub keys: HashMap<u16, DecapsulationKey<MlKem768>>,
}

static SERVER_MLKEM_KEYS: OnceLock<ServerMlKemKeys> = OnceLock::new();
static LEGACY_AES256_KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();

fn hex_nibble(ch: u8) -> Option<u8> {
  match ch {
    b'0'..=b'9' => Some(ch - b'0'),
    b'a'..=b'f' => Some(ch - b'a' + 10),
    b'A'..=b'F' => Some(ch - b'A' + 10),
    _ => None,
  }
}

pub fn decode_hex_bytes(input: &str) -> Result<Vec<u8>, String> {
  let trimmed = input.trim();
  if trimmed.len() % 2 != 0 {
    return Err("Invalid hex payload length".to_string());
  }

  let bytes = trimmed.as_bytes();
  let mut decoded = Vec::with_capacity(bytes.len() / 2);
  let mut index = 0usize;
  while index < bytes.len() {
    let high = hex_nibble(bytes[index]).ok_or_else(|| "Invalid hex character".to_string())?;
    let low = hex_nibble(bytes[index + 1]).ok_or_else(|| "Invalid hex character".to_string())?;
    decoded.push((high << 4) | low);
    index += 2;
  }
  Ok(decoded)
}

pub fn encode_hex_bytes(payload: &[u8]) -> String {
  const HEX: &[u8; 16] = b"0123456789abcdef";
  let mut encoded = String::with_capacity(payload.len() * 2);
  for byte in payload {
    encoded.push(HEX[(byte >> 4) as usize] as char);
    encoded.push(HEX[(byte & 0x0f) as usize] as char);
  }
  encoded
}

fn parse_mlkem_seed(hex_seed: &str) -> Result<DecapsulationKey<MlKem768>, String> {
  let seed_bytes = decode_hex_bytes(hex_seed)?;
  if seed_bytes.len() != 64 {
    return Err(format!(
      "ML-KEM-768 seed must be exactly 64 bytes (128 hex chars), got {} bytes",
      seed_bytes.len()
    ));
  }
  let mut arr = [0u8; 64];
  arr.copy_from_slice(&seed_bytes);
  let seed: Seed = arr.into();
  Ok(DecapsulationKey::<MlKem768>::from_seed(seed))
}

/// Loads the active (and any rotated previous) server ML-KEM-768 keypairs from environment variables.
pub fn init_server_mlkem_keys_from_env() -> Result<u16, String> {
  if let Some(existing) = SERVER_MLKEM_KEYS.get() {
    return Ok(existing.active_version);
  }

  let active_version = match std::env::var("MLKEM_AT_REST_KEY_VERSION") {
    Ok(val) if !val.trim().is_empty() => {
      let parsed: u16 = val
        .trim()
        .parse()
        .map_err(|_| format!("Invalid MLKEM_AT_REST_KEY_VERSION '{}'", val))?;
      if parsed == 0 {
        return Err("MLKEM_AT_REST_KEY_VERSION must be >= 1".to_string());
      }
      parsed
    }
    _ => 1,
  };

  let active_seed_hex = std::env::var("MLKEM_AT_REST_SEED")
    .map_err(|_| "Missing MLKEM_AT_REST_SEED in .env/MLKEM_AT_REST.env or shell".to_string())?;
  let active_dk = parse_mlkem_seed(&active_seed_hex)?;

  let mut keys = HashMap::new();
  keys.insert(active_version, active_dk);

  if let Ok(prev_raw) = std::env::var("MLKEM_AT_REST_PREVIOUS_KEYS") {
    for entry in prev_raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
      let (ver_str, seed_hex) = entry.split_once(':').ok_or_else(|| {
        "MLKEM_AT_REST_PREVIOUS_KEYS entries must have format <version>:<128-hex-seed>".to_string()
      })?;
      let ver: u16 = ver_str
        .trim()
        .parse()
        .map_err(|_| format!("Invalid previous key version '{}'", ver_str))?;
      if ver == active_version {
        return Err(format!(
          "Duplicate key version {} in MLKEM_AT_REST_PREVIOUS_KEYS",
          ver
        ));
      }
      keys.insert(ver, parse_mlkem_seed(seed_hex)?);
    }
  }

  let _ = SERVER_MLKEM_KEYS.set(ServerMlKemKeys {
    active_version,
    keys,
  });

  Ok(active_version)
}

/// Optionally loads the legacy 32-byte AES256_KEY as a read-only fallback for enc1: rows.
pub fn init_legacy_aes256_from_env() -> Result<bool, String> {
  if let Some(existing) = LEGACY_AES256_KEY.get() {
    return Ok(existing.is_some());
  }

  match std::env::var("AES256_KEY") {
    Ok(key_str) if !key_str.is_empty() => {
      let bytes = key_str.as_bytes();
      if bytes.len() != 32 {
        return Err(format!(
          "Legacy AES256_KEY must be exactly 32 bytes long. Provided key was {} bytes.",
          bytes.len()
        ));
      }
      let mut key_bytes = [0u8; 32];
      key_bytes.copy_from_slice(bytes);
      let _ = LEGACY_AES256_KEY.set(Some(key_bytes));
      Ok(true)
    }
    _ => {
      let _ = LEGACY_AES256_KEY.set(None);
      Ok(false)
    }
  }
}

fn derive_at_rest_row_key(shared_secret: &[u8], key_version: u16) -> Result<[u8; 32], String> {
  let hk = Hkdf::<Sha256>::new(None, shared_secret);
  let mut info = Vec::with_capacity(AT_REST_HKDF_INFO_PREFIX.len() + 2);
  info.extend_from_slice(AT_REST_HKDF_INFO_PREFIX);
  info.extend_from_slice(&key_version.to_be_bytes());
  let mut row_key = [0u8; 32];
  hk.expand(&info, &mut row_key)
    .map_err(|_| "HKDF expansion failed".to_string())?;
  Ok(row_key)
}

pub fn active_server_key_version() -> Result<u16, String> {
  SERVER_MLKEM_KEYS
    .get()
    .map(|k| k.active_version)
    .ok_or_else(|| "SERVER_MLKEM_KEYS not initialized".to_string())
}

pub fn is_at_rest_mlkem_payload(raw: &[u8]) -> bool {
  raw.len() >= AT_REST_HEADER_LEN + 16 && raw.starts_with(AT_REST_MAGIC)
}

pub fn wrap_at_rest_with_keys(
  server_keys: &ServerMlKemKeys,
  inner_payload: &[u8],
) -> Result<(Vec<u8>, u16), String> {
  let version = server_keys.active_version;
  let dk = server_keys
    .keys
    .get(&version)
    .ok_or_else(|| format!("Active server ML-KEM key version {} missing", version))?;
  let ek = dk.encapsulation_key();

  let (ct, shared_secret) = ek.encapsulate();
  let row_key = derive_at_rest_row_key(shared_secret.as_slice(), version)?;

  let mut nonce_bytes = [0u8; AT_REST_NONCE_LEN];
  rand::thread_rng().fill(&mut nonce_bytes);

  let header_prefix_len = 4 + 2 + MLKEM768_CIPHERTEXT_LEN;
  let mut aad = Vec::with_capacity(header_prefix_len);
  aad.extend_from_slice(AT_REST_MAGIC);
  aad.extend_from_slice(&version.to_be_bytes());
  aad.extend_from_slice(ct.as_slice());

  let cipher = Aes256Gcm::new(GenericArray::from_slice(&row_key));
  let nonce = Nonce::from_slice(&nonce_bytes);
  let aes_ct = cipher
    .encrypt(
      nonce,
      Payload {
        msg: inner_payload,
        aad: &aad,
      },
    )
    .map_err(|_| "At-rest AES-256-GCM encryption failed".to_string())?;

  let mut out = Vec::with_capacity(AT_REST_HEADER_LEN + aes_ct.len());
  out.extend_from_slice(&aad);
  out.extend_from_slice(&nonce_bytes);
  out.extend_from_slice(&aes_ct);

  Ok((out, version))
}

pub fn unwrap_at_rest_with_keys(
  server_keys: &ServerMlKemKeys,
  blob: &[u8],
) -> Result<Vec<u8>, String> {
  if !is_at_rest_mlkem_payload(blob) {
    return Err("Invalid ML-KEM at-rest payload".to_string());
  }

  let version = u16::from_be_bytes([blob[4], blob[5]]);
  let dk = server_keys
    .keys
    .get(&version)
    .ok_or_else(|| format!("Unknown server ML-KEM key version {}", version))?;

  let ct_end = 6 + MLKEM768_CIPHERTEXT_LEN;
  let ct = Ciphertext::<MlKem768>::try_from(&blob[6..ct_end])
    .map_err(|_| "Invalid ML-KEM ciphertext length".to_string())?;

  let shared_secret = dk.decapsulate(&ct);
  let row_key = derive_at_rest_row_key(shared_secret.as_slice(), version)?;

  let nonce_end = ct_end + AT_REST_NONCE_LEN;
  let nonce = Nonce::from_slice(&blob[ct_end..nonce_end]);
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&row_key));

  cipher
    .decrypt(
      nonce,
      Payload {
        msg: &blob[nonce_end..],
        aad: &blob[..ct_end],
      },
    )
    .map_err(|_| "At-rest AES-256-GCM decryption failed".to_string())
}

pub fn wrap_at_rest(inner_payload: &[u8]) -> Result<(Vec<u8>, u16), String> {
  let server_keys = SERVER_MLKEM_KEYS
    .get()
    .ok_or_else(|| "SERVER_MLKEM_KEYS not initialized".to_string())?;
  wrap_at_rest_with_keys(server_keys, inner_payload)
}

pub fn unwrap_at_rest(blob: &[u8]) -> Result<Vec<u8>, String> {
  let server_keys = SERVER_MLKEM_KEYS
    .get()
    .ok_or_else(|| "SERVER_MLKEM_KEYS not initialized".to_string())?;
  unwrap_at_rest_with_keys(server_keys, blob)
}

pub fn decrypt_legacy_aes256_with_key(
  key_bytes: &[u8; 32],
  encrypted_data: &[u8],
) -> Result<String, String> {
  if encrypted_data.len() < 12 + 16 {
    return Err("Invalid encrypted data: too short".to_string());
  }
  let (nonce_bytes, ciphertext) = encrypted_data.split_at(12);
  let nonce = Nonce::from_slice(nonce_bytes);
  let cipher = Aes256Gcm::new(GenericArray::from_slice(key_bytes));

  let decrypted_bytes = cipher
    .decrypt(nonce, ciphertext)
    .map_err(|_| "Legacy AES-256-GCM decryption failed".to_string())?;
  String::from_utf8(decrypted_bytes)
    .map_err(|_| "Failed to convert decrypted bytes to string".to_string())
}

pub fn decode_dm_hex_payload(input: &str) -> Result<Vec<u8>, String> {
  decode_hex_bytes(input)
}

pub fn encode_dm_encrypted_payload(payload: &[u8]) -> String {
  let mut encoded = String::with_capacity(5 + payload.len() * 2);
  encoded.push_str("enc1:");
  encoded.push_str(&encode_hex_bytes(payload));
  encoded
}

pub fn encode_dm_message_for_storage(plaintext: &str) -> Result<Vec<u8>, String> {
  let (wrapped, _) = wrap_at_rest(plaintext.as_bytes())?;
  Ok(wrapped)
}

pub fn encode_dm_message_for_storage_with_version(
  plaintext: &str,
) -> Result<(Vec<u8>, u16), String> {
  wrap_at_rest(plaintext.as_bytes())
}

/// Decodes legacy (enc1:, raw AES-256-GCM, or plaintext) DM payloads without ML-KEM at-rest framing.
pub fn decode_legacy_dm_message_with_key(
  legacy_key: Option<&[u8; 32]>,
  raw_message: &[u8],
) -> Result<String, String> {
  if let Some(key) = legacy_key {
    if let Ok(decrypted) = decrypt_legacy_aes256_with_key(key, raw_message) {
      return Ok(decrypted);
    }
  }

  let as_text = std::str::from_utf8(raw_message)
    .map_err(|_| "Failed to decode stored DM message as UTF-8".to_string())?;

  if let Some(hex_payload) = as_text.strip_prefix("enc1:") {
    let key = legacy_key.ok_or_else(|| {
      "Found legacy enc1: DM payload, but AES256_KEY is not configured".to_string()
    })?;
    let decoded = decode_dm_hex_payload(hex_payload)?;
    return decrypt_legacy_aes256_with_key(key, &decoded);
  }

  Ok(as_text.to_string())
}

pub fn decode_dm_message_from_storage(raw_message: &[u8]) -> Result<String, String> {
  if raw_message.starts_with(AT_REST_MAGIC) {
    let plaintext_bytes = unwrap_at_rest(raw_message)?;
    return String::from_utf8(plaintext_bytes)
      .map_err(|_| "Failed to convert decrypted bytes to string".to_string());
  }

  let legacy_key = LEGACY_AES256_KEY.get().and_then(|opt| opt.as_ref());
  decode_legacy_dm_message_with_key(legacy_key, raw_message)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn test_server_keys() -> ServerMlKemKeys {
    let dk1 = parse_mlkem_seed(&"11".repeat(64)).unwrap();
    let dk2 = parse_mlkem_seed(&"22".repeat(64)).unwrap();
    let mut keys = HashMap::new();
    keys.insert(1, dk1);
    keys.insert(2, dk2);
    ServerMlKemKeys {
      active_version: 2,
      keys,
    }
  }

  #[test]
  fn test_mlkem_at_rest_roundtrip_and_tamper_detection() {
    let server_keys = test_server_keys();
    let plaintext = b"hello post-quantum world";
    let (mut wrapped, version) = wrap_at_rest_with_keys(&server_keys, plaintext).unwrap();
    assert_eq!(version, 2);
    assert!(is_at_rest_mlkem_payload(&wrapped));
    assert_eq!(wrapped.len(), AT_REST_HEADER_LEN + plaintext.len() + 16);

    let unwrapped = unwrap_at_rest_with_keys(&server_keys, &wrapped).unwrap();
    assert_eq!(unwrapped, plaintext);

    // Tampering with ciphertext or KEM header must fail AEAD verification.
    let last = wrapped.len() - 1;
    wrapped[last] ^= 0x01;
    assert!(unwrap_at_rest_with_keys(&server_keys, &wrapped).is_err());

    let (mut wrapped2, _) = wrap_at_rest_with_keys(&server_keys, plaintext).unwrap();
    wrapped2[10] ^= 0xff;
    assert!(unwrap_at_rest_with_keys(&server_keys, &wrapped2).is_err());
  }

  #[test]
  fn test_mlkem_key_rotation_reads_previous_version() {
    let dk1 = parse_mlkem_seed(&"aa".repeat(64)).unwrap();
    let mut old_map = HashMap::new();
    old_map.insert(1, dk1);
    let old_keys = ServerMlKemKeys {
      active_version: 1,
      keys: old_map,
    };

    let (wrapped_v1, ver) = wrap_at_rest_with_keys(&old_keys, b"secret v1").unwrap();
    assert_eq!(ver, 1);

    let dk1_copy = parse_mlkem_seed(&"aa".repeat(64)).unwrap();
    let dk2 = parse_mlkem_seed(&"bb".repeat(64)).unwrap();
    let mut rotated_map = HashMap::new();
    rotated_map.insert(1, dk1_copy);
    rotated_map.insert(2, dk2);
    let rotated_keys = ServerMlKemKeys {
      active_version: 2,
      keys: rotated_map,
    };

    let unwrapped = unwrap_at_rest_with_keys(&rotated_keys, &wrapped_v1).unwrap();
    assert_eq!(unwrapped, b"secret v1");
  }

  #[test]
  fn test_legacy_enc1_decode_and_missing_key_error() {
    let key = *b"84727492034857264712048395726394";
    let nonce_bytes = [7u8; 12];
    let cipher = Aes256Gcm::new(GenericArray::from_slice(&key));
    let ct = cipher
      .encrypt(Nonce::from_slice(&nonce_bytes), b"legacy secret".as_ref())
      .unwrap();
    let mut payload = Vec::from(nonce_bytes);
    payload.extend_from_slice(&ct);
    let enc1 = encode_dm_encrypted_payload(&payload);

    let decoded = decode_legacy_dm_message_with_key(Some(&key), enc1.as_bytes()).unwrap();
    assert_eq!(decoded, "legacy secret");
    assert!(decode_legacy_dm_message_with_key(None, enc1.as_bytes()).is_err());
  }
}
