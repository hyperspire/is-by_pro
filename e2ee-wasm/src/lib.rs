use aes_gcm::{
  aead::{generic_array::GenericArray, Aead, KeyInit, Payload},
  Aes256Gcm, Nonce,
};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hkdf::Hkdf;
use ml_kem::{
  kem::{Ciphertext, Decapsulate, Encapsulate, KeyExport},
  DecapsulationKey, EncapsulationKey, MlKem768, Seed,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use wasm_bindgen::prelude::*;

const KDF_PARAMS_DEFAULT: &str = "argon2id:v19:m=19456,t=2,p=1";
const CEK_WRAP_INFO: &[u8] = b"is-by-e2ee-dm-cek-v2";
const MLKEM768_EK_LEN: usize = 1184;
const MLKEM768_CT_LEN: usize = 1088;

#[derive(Serialize)]
struct GeneratedKeyBackup {
  public_key_b64: String,
  private_seed_b64: String,
  encrypted_private_key_b64: String,
  kdf_salt_b64: String,
  kdf_params: String,
  private_key_nonce_b64: String,
}

#[derive(Serialize)]
struct UnwrappedKeyBackup {
  private_seed_b64: String,
  public_key_b64: String,
}

#[derive(Serialize, Deserialize)]
pub struct DmE2eeEnvelope {
  pub v: u8,
  pub alg: String,
  pub sender_key_id: u64,
  pub recipient_key_id: u64,
  pub kem_ct_recipient: String,
  pub wrapped_cek_recipient: String,
  pub kem_ct_sender: String,
  pub wrapped_cek_sender: String,
  pub nonce: String,
  pub ciphertext: String,
}

#[derive(Deserialize)]
pub struct ProjectRecipientPubKey {
  pub uid: i64,
  pub key_id: u64,
  pub public_key_b64: String,
}

#[derive(Serialize, Deserialize)]
pub struct ProjectDmMemberKey {
  pub recipient_uid: i64,
  pub key_id: u64,
  pub kem_ciphertext_b64: String,
  pub wrapped_cek_b64: String,
}

#[derive(Serialize, Deserialize)]
pub struct ProjectDmE2eeEnvelope {
  pub v: u8,
  pub alg: String,
  pub nonce: String,
  pub ciphertext: String,
  pub keys: Vec<ProjectDmMemberKey>,
}

fn fill_random(buf: &mut [u8]) -> Result<(), String> {
  getrandom::fill(buf).map_err(|e| format!("CSPRNG failed: {}", e))
}

fn parse_argon2_params(params_str: &str) -> Result<Params, String> {
  let mut m_cost = 19456u32;
  let mut t_cost = 2u32;
  let mut p_cost = 1u32;

  if let Some(kv_part) = params_str.strip_prefix("argon2id:v19:") {
    for part in kv_part.split(',') {
      if let Some((k, v)) = part.split_once('=') {
        let parsed = v
          .trim()
          .parse::<u32>()
          .map_err(|_| format!("Invalid Argon2 parameter '{}'", part))?;
        match k.trim() {
          "m" => m_cost = parsed,
          "t" => t_cost = parsed,
          "p" => p_cost = parsed,
          _ => {}
        }
      }
    }
  }

  Params::new(m_cost, t_cost, p_cost, Some(32))
    .map_err(|e| format!("Invalid Argon2 parameters: {}", e))
}

fn derive_wrapping_key(passphrase: &str, salt: &[u8], params_str: &str) -> Result<[u8; 32], String> {
  if passphrase.is_empty() {
    return Err("Recovery passphrase cannot be empty".to_string());
  }
  let params = parse_argon2_params(params_str)?;
  let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
  let mut key = [0u8; 32];
  argon2
    .hash_password_into(passphrase.as_bytes(), salt, &mut key)
    .map_err(|e| format!("Argon2id key derivation failed: {}", e))?;
  Ok(key)
}

fn dk_from_seed_b64(seed_b64: &str) -> Result<DecapsulationKey<MlKem768>, String> {
  let seed_bytes = B64
    .decode(seed_b64.trim())
    .map_err(|_| "Invalid base64 private seed".to_string())?;
  if seed_bytes.len() != 64 {
    return Err("Private seed must be 64 bytes".to_string());
  }
  let mut seed_arr = [0u8; 64];
  seed_arr.copy_from_slice(&seed_bytes);
  let seed: Seed = seed_arr.into();
  Ok(DecapsulationKey::<MlKem768>::from_seed(seed))
}

fn ek_from_b64(pub_b64: &str) -> Result<EncapsulationKey<MlKem768>, String> {
  let pub_bytes = B64
    .decode(pub_b64.trim())
    .map_err(|_| "Invalid base64 public key".to_string())?;
  if pub_bytes.len() != MLKEM768_EK_LEN {
    return Err(format!(
      "ML-KEM-768 public key must be {} bytes, got {}",
      MLKEM768_EK_LEN,
      pub_bytes.len()
    ));
  }
  let encoded = ml_kem::array::Array::try_from(pub_bytes.as_slice())
    .map_err(|_| "Invalid public key array".to_string())?;
  EncapsulationKey::<MlKem768>::new(&encoded)
    .map_err(|_| "Invalid ML-KEM-768 encapsulation key".to_string())
}

fn derive_cek_wrap_key(shared_secret: &[u8]) -> Result<[u8; 32], String> {
  let hk = Hkdf::<Sha256>::new(None, shared_secret);
  let mut out = [0u8; 32];
  hk.expand(CEK_WRAP_INFO, &mut out)
    .map_err(|_| "HKDF expansion failed".to_string())?;
  Ok(out)
}

fn encapsulate_cek(
  ek: &EncapsulationKey<MlKem768>,
  cek: &[u8; 32],
  aad: &[u8],
) -> Result<(String, String), String> {
  let (ct, ss) = ek.encapsulate();
  let wrap_key = derive_cek_wrap_key(ss.as_slice())?;
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&wrap_key));
  let zero_nonce = Nonce::from_slice(&[0u8; 12]);
  let wrapped = cipher
    .encrypt(zero_nonce, Payload { msg: cek, aad })
    .map_err(|_| "CEK wrap failed".to_string())?;
  Ok((B64.encode(ct.as_slice()), B64.encode(&wrapped)))
}

fn decapsulate_cek(
  dk: &DecapsulationKey<MlKem768>,
  kem_ct_b64: &str,
  wrapped_cek_b64: &str,
  aad: &[u8],
) -> Result<[u8; 32], String> {
  let ct_bytes = B64
    .decode(kem_ct_b64.trim())
    .map_err(|_| "Invalid KEM ciphertext base64".to_string())?;
  if ct_bytes.len() != MLKEM768_CT_LEN {
    return Err("Invalid ML-KEM-768 ciphertext length".to_string());
  }
  let ct = Ciphertext::<MlKem768>::try_from(ct_bytes.as_slice())
    .map_err(|_| "Invalid ML-KEM-768 ciphertext".to_string())?;

  let wrapped_bytes = B64
    .decode(wrapped_cek_b64.trim())
    .map_err(|_| "Invalid wrapped CEK base64".to_string())?;

  let ss = dk.decapsulate(&ct);
  let wrap_key = derive_cek_wrap_key(ss.as_slice())?;
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&wrap_key));
  let zero_nonce = Nonce::from_slice(&[0u8; 12]);
  let cek_vec = cipher
    .decrypt(
      zero_nonce,
      Payload {
        msg: &wrapped_bytes,
        aad,
      },
    )
    .map_err(|_| "Failed to unwrap message key".to_string())?;

  if cek_vec.len() != 32 {
    return Err("Unwrapped CEK has invalid length".to_string());
  }
  let mut cek = [0u8; 32];
  cek.copy_from_slice(&cek_vec);
  Ok(cek)
}

fn dm_aad(sender_key_id: u64, recipient_key_id: u64) -> Vec<u8> {
  format!("is-by-dm-e2ee-v2:{}:{}", sender_key_id, recipient_key_id).into_bytes()
}

fn project_dm_aad(recipient_uid: i64, key_id: u64) -> Vec<u8> {
  format!("is-by-project-dm-e2ee-v2:{}:{}", recipient_uid, key_id).into_bytes()
}

pub fn generate_keypair_with_backup_inner(passphrase: &str) -> Result<String, String> {
  let mut seed_bytes = [0u8; 64];
  fill_random(&mut seed_bytes)?;
  let seed: Seed = seed_bytes.into();
  let dk = DecapsulationKey::<MlKem768>::from_seed(seed);
  let ek_bytes = dk.encapsulation_key().to_bytes();

  let mut salt = [0u8; 16];
  fill_random(&mut salt)?;
  let mut nonce_bytes = [0u8; 12];
  fill_random(&mut nonce_bytes)?;

  let wrapping_key = derive_wrapping_key(passphrase, &salt, KDF_PARAMS_DEFAULT)?;
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&wrapping_key));
  let encrypted_private_key = cipher
    .encrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: &seed_bytes,
        aad: ek_bytes.as_slice(),
      },
    )
    .map_err(|_| "Failed to encrypt private key backup".to_string())?;

  let out = GeneratedKeyBackup {
    public_key_b64: B64.encode(ek_bytes.as_slice()),
    private_seed_b64: B64.encode(seed_bytes),
    encrypted_private_key_b64: B64.encode(encrypted_private_key),
    kdf_salt_b64: B64.encode(salt),
    kdf_params: KDF_PARAMS_DEFAULT.to_string(),
    private_key_nonce_b64: B64.encode(nonce_bytes),
  };

  serde_json::to_string(&out).map_err(|e| format!("Serialization failed: {}", e))
}

pub fn unwrap_private_key_backup_inner(
  passphrase: &str,
  encrypted_private_key_b64: &str,
  kdf_salt_b64: &str,
  kdf_params: &str,
  nonce_b64: &str,
  expected_public_key_b64: &str,
) -> Result<String, String> {
  let encrypted = B64
    .decode(encrypted_private_key_b64.trim())
    .map_err(|_| "Invalid encrypted private key base64".to_string())?;
  let salt = B64
    .decode(kdf_salt_b64.trim())
    .map_err(|_| "Invalid KDF salt base64".to_string())?;
  let nonce_bytes = B64
    .decode(nonce_b64.trim())
    .map_err(|_| "Invalid backup nonce base64".to_string())?;
  if nonce_bytes.len() != 12 {
    return Err("Backup nonce must be 12 bytes".to_string());
  }
  let expected_ek = B64
    .decode(expected_public_key_b64.trim())
    .map_err(|_| "Invalid public key base64".to_string())?;

  let wrapping_key = derive_wrapping_key(passphrase, &salt, kdf_params)?;
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&wrapping_key));
  let seed_bytes = cipher
    .decrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: &encrypted,
        aad: &expected_ek,
      },
    )
    .map_err(|_| "Incorrect recovery passphrase or corrupted key backup".to_string())?;

  if seed_bytes.len() != 64 {
    return Err("Decrypted private seed has invalid length".to_string());
  }
  let mut seed_arr = [0u8; 64];
  seed_arr.copy_from_slice(&seed_bytes);
  let dk = DecapsulationKey::<MlKem768>::from_seed(seed_arr.into());
  let derived_ek = dk.encapsulation_key().to_bytes();
  if derived_ek.as_slice() != expected_ek.as_slice() {
    return Err("Recovered private key does not match public key".to_string());
  }

  let out = UnwrappedKeyBackup {
    private_seed_b64: B64.encode(seed_bytes),
    public_key_b64: B64.encode(derived_ek.as_slice()),
  };
  serde_json::to_string(&out).map_err(|e| format!("Serialization failed: {}", e))
}

pub fn encrypt_dm_envelope_inner(
  plaintext: &str,
  recipient_key_id: u64,
  recipient_pub_b64: &str,
  sender_key_id: u64,
  sender_pub_b64: &str,
) -> Result<String, String> {
  let recipient_ek = ek_from_b64(recipient_pub_b64)?;
  let sender_ek = ek_from_b64(sender_pub_b64)?;

  let mut cek = [0u8; 32];
  fill_random(&mut cek)?;
  let mut nonce_bytes = [0u8; 12];
  fill_random(&mut nonce_bytes)?;

  let aad = dm_aad(sender_key_id, recipient_key_id);
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&cek));
  let ciphertext = cipher
    .encrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: plaintext.as_bytes(),
        aad: &aad,
      },
    )
    .map_err(|_| "DM encryption failed".to_string())?;

  let (kem_ct_recipient, wrapped_cek_recipient) = encapsulate_cek(&recipient_ek, &cek, &aad)?;
  let (kem_ct_sender, wrapped_cek_sender) = encapsulate_cek(&sender_ek, &cek, &aad)?;

  let envelope = DmE2eeEnvelope {
    v: 2,
    alg: "ML-KEM-768+AES-256-GCM".to_string(),
    sender_key_id,
    recipient_key_id,
    kem_ct_recipient,
    wrapped_cek_recipient,
    kem_ct_sender,
    wrapped_cek_sender,
    nonce: B64.encode(nonce_bytes),
    ciphertext: B64.encode(ciphertext),
  };

  serde_json::to_string(&envelope).map_err(|e| format!("Envelope serialization failed: {}", e))
}

pub fn decrypt_dm_envelope_inner(
  envelope_json: &str,
  my_seed_b64: &str,
  is_mine: bool,
) -> Result<String, String> {
  let envelope: DmE2eeEnvelope =
    serde_json::from_str(envelope_json).map_err(|_| "Invalid E2EE DM envelope".to_string())?;
  if envelope.v != 2 {
    return Err(format!("Unsupported E2EE version {}", envelope.v));
  }

  let dk = dk_from_seed_b64(my_seed_b64)?;
  let aad = dm_aad(envelope.sender_key_id, envelope.recipient_key_id);

  let (primary_ct, primary_wrap, fallback_ct, fallback_wrap) = if is_mine {
    (
      &envelope.kem_ct_sender,
      &envelope.wrapped_cek_sender,
      &envelope.kem_ct_recipient,
      &envelope.wrapped_cek_recipient,
    )
  } else {
    (
      &envelope.kem_ct_recipient,
      &envelope.wrapped_cek_recipient,
      &envelope.kem_ct_sender,
      &envelope.wrapped_cek_sender,
    )
  };

  let cek = decapsulate_cek(&dk, primary_ct, primary_wrap, &aad)
    .or_else(|_| decapsulate_cek(&dk, fallback_ct, fallback_wrap, &aad))?;

  let nonce_bytes = B64
    .decode(envelope.nonce.trim())
    .map_err(|_| "Invalid message nonce base64".to_string())?;
  if nonce_bytes.len() != 12 {
    return Err("Invalid message nonce length".to_string());
  }
  let ct_bytes = B64
    .decode(envelope.ciphertext.trim())
    .map_err(|_| "Invalid message ciphertext base64".to_string())?;

  let cipher = Aes256Gcm::new(GenericArray::from_slice(&cek));
  let plaintext_bytes = cipher
    .decrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: &ct_bytes,
        aad: &aad,
      },
    )
    .map_err(|_| "Failed to decrypt DM ciphertext".to_string())?;

  String::from_utf8(plaintext_bytes).map_err(|_| "Decrypted DM is not valid UTF-8".to_string())
}

pub fn encrypt_project_dm_envelope_inner(
  plaintext: &str,
  recipients_json: &str,
) -> Result<String, String> {
  let recipients: Vec<ProjectRecipientPubKey> = serde_json::from_str(recipients_json)
    .map_err(|_| "Invalid project recipients JSON".to_string())?;
  if recipients.is_empty() {
    return Err("No recipients with active ML-KEM keys".to_string());
  }

  let mut cek = [0u8; 32];
  fill_random(&mut cek)?;
  let mut nonce_bytes = [0u8; 12];
  fill_random(&mut nonce_bytes)?;

  let body_aad = b"is-by-project-dm-e2ee-v2";
  let cipher = Aes256Gcm::new(GenericArray::from_slice(&cek));
  let ciphertext = cipher
    .encrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: plaintext.as_bytes(),
        aad: body_aad,
      },
    )
    .map_err(|_| "Project DM encryption failed".to_string())?;

  let mut keys = Vec::with_capacity(recipients.len());
  for r in recipients {
    let ek = ek_from_b64(&r.public_key_b64)?;
    let aad = project_dm_aad(r.uid, r.key_id);
    let (kem_ciphertext_b64, wrapped_cek_b64) = encapsulate_cek(&ek, &cek, &aad)?;
    keys.push(ProjectDmMemberKey {
      recipient_uid: r.uid,
      key_id: r.key_id,
      kem_ciphertext_b64,
      wrapped_cek_b64,
    });
  }

  let out = ProjectDmE2eeEnvelope {
    v: 2,
    alg: "ML-KEM-768+AES-256-GCM".to_string(),
    nonce: B64.encode(nonce_bytes),
    ciphertext: B64.encode(ciphertext),
    keys,
  };

  serde_json::to_string(&out).map_err(|e| format!("Project DM serialization failed: {}", e))
}

pub fn decrypt_project_dm_envelope_inner(
  ciphertext_b64: &str,
  nonce_b64: &str,
  kem_ct_b64: &str,
  wrapped_cek_b64: &str,
  recipient_uid: i64,
  key_id: u64,
  my_seed_b64: &str,
) -> Result<String, String> {
  let dk = dk_from_seed_b64(my_seed_b64)?;
  let aad = project_dm_aad(recipient_uid, key_id);
  let cek = decapsulate_cek(&dk, kem_ct_b64, wrapped_cek_b64, &aad)?;

  let nonce_bytes = B64
    .decode(nonce_b64.trim())
    .map_err(|_| "Invalid project DM nonce base64".to_string())?;
  if nonce_bytes.len() != 12 {
    return Err("Invalid project DM nonce length".to_string());
  }
  let ct_bytes = B64
    .decode(ciphertext_b64.trim())
    .map_err(|_| "Invalid project DM ciphertext base64".to_string())?;

  let cipher = Aes256Gcm::new(GenericArray::from_slice(&cek));
  let plaintext_bytes = cipher
    .decrypt(
      Nonce::from_slice(&nonce_bytes),
      Payload {
        msg: &ct_bytes,
        aad: b"is-by-project-dm-e2ee-v2",
      },
    )
    .map_err(|_| "Failed to decrypt project DM".to_string())?;

  String::from_utf8(plaintext_bytes).map_err(|_| "Decrypted project DM is not valid UTF-8".to_string())
}

fn to_js_err(err: String) -> JsValue {
  JsValue::from_str(&err)
}

fn js_id_to_u64(val: f64) -> Result<u64, JsValue> {
  if !val.is_finite() || val < 0.0 {
    return Err(JsValue::from_str("Invalid numeric ID"));
  }
  Ok(val as u64)
}

#[wasm_bindgen]
pub fn generate_keypair_with_backup(passphrase: &str) -> Result<String, JsValue> {
  generate_keypair_with_backup_inner(passphrase).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn unwrap_private_key_backup(
  passphrase: &str,
  encrypted_private_key_b64: &str,
  kdf_salt_b64: &str,
  kdf_params: &str,
  nonce_b64: &str,
  expected_public_key_b64: &str,
) -> Result<String, JsValue> {
  unwrap_private_key_backup_inner(
    passphrase,
    encrypted_private_key_b64,
    kdf_salt_b64,
    kdf_params,
    nonce_b64,
    expected_public_key_b64,
  )
  .map_err(to_js_err)
}

#[wasm_bindgen]
pub fn encrypt_dm_envelope(
  plaintext: &str,
  recipient_key_id: f64,
  recipient_pub_b64: &str,
  sender_key_id: f64,
  sender_pub_b64: &str,
) -> Result<String, JsValue> {
  encrypt_dm_envelope_inner(
    plaintext,
    js_id_to_u64(recipient_key_id)?,
    recipient_pub_b64,
    js_id_to_u64(sender_key_id)?,
    sender_pub_b64,
  )
  .map_err(to_js_err)
}

#[wasm_bindgen]
pub fn decrypt_dm_envelope(
  envelope_json: &str,
  my_seed_b64: &str,
  is_mine: bool,
) -> Result<String, JsValue> {
  decrypt_dm_envelope_inner(envelope_json, my_seed_b64, is_mine).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn encrypt_project_dm_envelope(
  plaintext: &str,
  recipients_json: &str,
) -> Result<String, JsValue> {
  encrypt_project_dm_envelope_inner(plaintext, recipients_json).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn decrypt_project_dm_envelope(
  ciphertext_b64: &str,
  nonce_b64: &str,
  kem_ct_b64: &str,
  wrapped_cek_b64: &str,
  recipient_uid: f64,
  key_id: f64,
  my_seed_b64: &str,
) -> Result<String, JsValue> {
  if !recipient_uid.is_finite() {
    return Err(JsValue::from_str("Invalid recipient_uid"));
  }
  decrypt_project_dm_envelope_inner(
    ciphertext_b64,
    nonce_b64,
    kem_ct_b64,
    wrapped_cek_b64,
    recipient_uid as i64,
    js_id_to_u64(key_id)?,
    my_seed_b64,
  )
  .map_err(to_js_err)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_keypair_backup_and_dm_roundtrip() {
    let alice_json = generate_keypair_with_backup_inner("alice-strong-passphrase").unwrap();
    let alice: serde_json::Value = serde_json::from_str(&alice_json).unwrap();
    let bob_json = generate_keypair_with_backup_inner("bob-strong-passphrase").unwrap();
    let bob: serde_json::Value = serde_json::from_str(&bob_json).unwrap();

    // Unwrap backup with correct and wrong passphrases.
    assert!(unwrap_private_key_backup_inner(
      "wrong-pass",
      bob["encrypted_private_key_b64"].as_str().unwrap(),
      bob["kdf_salt_b64"].as_str().unwrap(),
      bob["kdf_params"].as_str().unwrap(),
      bob["private_key_nonce_b64"].as_str().unwrap(),
      bob["public_key_b64"].as_str().unwrap(),
    )
    .is_err());

    let unwrapped_bob_json = unwrap_private_key_backup_inner(
      "bob-strong-passphrase",
      bob["encrypted_private_key_b64"].as_str().unwrap(),
      bob["kdf_salt_b64"].as_str().unwrap(),
      bob["kdf_params"].as_str().unwrap(),
      bob["private_key_nonce_b64"].as_str().unwrap(),
      bob["public_key_b64"].as_str().unwrap(),
    )
    .unwrap();
    let unwrapped_bob: serde_json::Value = serde_json::from_str(&unwrapped_bob_json).unwrap();
    assert_eq!(
      unwrapped_bob["private_seed_b64"].as_str().unwrap(),
      bob["private_seed_b64"].as_str().unwrap()
    );

    // 1-on-1 DM roundtrip for both sender and recipient.
    let env = encrypt_dm_envelope_inner(
      "post-quantum secret DM",
      2,
      bob["public_key_b64"].as_str().unwrap(),
      1,
      alice["public_key_b64"].as_str().unwrap(),
    )
    .unwrap();

    let dec_bob = decrypt_dm_envelope_inner(&env, bob["private_seed_b64"].as_str().unwrap(), false).unwrap();
    let dec_alice = decrypt_dm_envelope_inner(&env, alice["private_seed_b64"].as_str().unwrap(), true).unwrap();
    assert_eq!(dec_bob, "post-quantum secret DM");
    assert_eq!(dec_alice, "post-quantum secret DM");
  }

  #[test]
  fn test_project_dm_roundtrip() {
    let alice: serde_json::Value =
      serde_json::from_str(&generate_keypair_with_backup_inner("p1").unwrap()).unwrap();
    let bob: serde_json::Value =
      serde_json::from_str(&generate_keypair_with_backup_inner("p2").unwrap()).unwrap();

    let recipients = serde_json::json!([
      { "uid": 10, "key_id": 100, "public_key_b64": alice["public_key_b64"] },
      { "uid": 20, "key_id": 200, "public_key_b64": bob["public_key_b64"] }
    ])
    .to_string();

    let env_json = encrypt_project_dm_envelope_inner("project room msg", &recipients).unwrap();
    let env: ProjectDmE2eeEnvelope = serde_json::from_str(&env_json).unwrap();
    assert_eq!(env.keys.len(), 2);

    let bob_key = env.keys.iter().find(|k| k.recipient_uid == 20).unwrap();
    let dec = decrypt_project_dm_envelope_inner(
      &env.ciphertext,
      &env.nonce,
      &bob_key.kem_ciphertext_b64,
      &bob_key.wrapped_cek_b64,
      20,
      200,
      bob["private_seed_b64"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(dec, "project room msg");
  }
}
