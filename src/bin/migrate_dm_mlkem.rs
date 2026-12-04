use is_by_pro::crypto::{
  decode_legacy_dm_message_with_key, encode_dm_message_for_storage_with_version,
  init_legacy_aes256_from_env, init_server_mlkem_keys_from_env, is_at_rest_mlkem_payload,
};
use is_by_pro::{AES256_KEY_ENV, MLKEM_AT_REST_ENV, MYSQL_ENV};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

#[derive(sqlx::FromRow)]
struct LegacyDmRow {
  id: i64,
  message: Vec<u8>,
}

struct MigrationStats {
  scanned: usize,
  migrated: usize,
  already_migrated: usize,
  failed: usize,
}

async fn connect_mysql() -> Result<MySqlPool, sqlx::Error> {
  let host = std::env::var("MYSQL_HOST").unwrap_or_else(|_| "localhost".to_string());
  let port = std::env::var("MYSQL_PORT")
    .ok()
    .and_then(|v| v.parse::<u16>().ok())
    .unwrap_or(3306);
  let user = std::env::var("MYSQL_USER").expect("Missing MYSQL_USER");
  let password = std::env::var("MYSQL_PASSWORD").expect("Missing MYSQL_PASSWORD");
  let database = std::env::var("MYSQL_DATABASE")
    .map(|db| db.trim_end_matches(';').to_string())
    .expect("Missing MYSQL_DATABASE");

  let options = sqlx::mysql::MySqlConnectOptions::new()
    .host(&host)
    .port(port)
    .username(&user)
    .password(&password)
    .database(&database);

  MySqlPoolOptions::new().max_connections(2).connect_with(options).await
}

async fn verify_table_ready(pool: &MySqlPool, table: &str) -> Result<(), String> {
  let data_type_bytes = sqlx::query_scalar::<_, Vec<u8>>(
    "SELECT DATA_TYPE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = 'message' LIMIT 1",
  )
  .bind(table)
  .fetch_optional(pool)
  .await
  .map_err(|e| format!("Failed to inspect {}.message: {}", table, e))?;

  let data_type = data_type_bytes
    .as_deref()
    .map(|b| String::from_utf8_lossy(b).to_ascii_lowercase());

  if data_type.as_deref() != Some("mediumblob") {
    return Err(format!(
      "Table {}.message has type {:?}; expected mediumblob. Run the updated server (or schema migration) first.",
      table, data_type
    ));
  }

  for col in ["encryption_version", "server_key_version"] {
    let count = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ?",
    )
    .bind(table)
    .bind(col)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to inspect {}.{}: {}", table, col, e))?;

    if count == 0 {
      return Err(format!(
        "Missing column {}.{}. Run the updated server (or schema migration) first.",
        table, col
      ));
    }
  }

  Ok(())
}

async fn migrate_table(
  pool: &MySqlPool,
  table: &str,
  legacy_key: Option<&[u8; 32]>,
  batch_size: i64,
  dry_run: bool,
) -> Result<MigrationStats, String> {
  verify_table_ready(pool, table).await?;

  let select_sql = format!(
    "SELECT id, message FROM {} WHERE id > ? ORDER BY id ASC LIMIT ?",
    table
  );
  let update_sql = format!(
    "UPDATE {} SET message = ?, encryption_version = 1, server_key_version = ? WHERE id = ?",
    table
  );

  let mut stats = MigrationStats {
    scanned: 0,
    migrated: 0,
    already_migrated: 0,
    failed: 0,
  };
  let mut last_id = 0i64;

  loop {
    let rows = sqlx::query_as::<_, LegacyDmRow>(&select_sql)
      .bind(last_id)
      .bind(batch_size)
      .fetch_all(pool)
      .await
      .map_err(|e| format!("Failed reading {} after id {}: {}", table, last_id, e))?;

    if rows.is_empty() {
      break;
    }

    let mut tx = if !dry_run {
      Some(
        pool
          .begin()
          .await
          .map_err(|e| format!("Failed to begin transaction for {}: {}", table, e))?,
      )
    } else {
      None
    };

    for row in rows {
      last_id = row.id;
      stats.scanned += 1;

      if is_at_rest_mlkem_payload(&row.message) {
        stats.already_migrated += 1;
        continue;
      }

      let plaintext = match decode_legacy_dm_message_with_key(legacy_key, &row.message) {
        Ok(pt) => pt,
        Err(err) => {
          eprintln!("[{}] row id={} decode failed: {}", table, row.id, err);
          stats.failed += 1;
          continue;
        }
      };

      let (wrapped, key_version) = match encode_dm_message_for_storage_with_version(&plaintext) {
        Ok(res) => res,
        Err(err) => {
          eprintln!("[{}] row id={} ML-KEM wrap failed: {}", table, row.id, err);
          stats.failed += 1;
          continue;
        }
      };

      if let Some(ref mut transaction) = tx {
        sqlx::query(&update_sql)
          .bind(wrapped)
          .bind(key_version as i16)
          .bind(row.id)
          .execute(&mut **transaction)
          .await
          .map_err(|e| format!("Failed updating {} row id={}: {}", table, row.id, e))?;
      }
      stats.migrated += 1;
    }

    if let Some(transaction) = tx {
      transaction
        .commit()
        .await
        .map_err(|e| format!("Failed committing batch for {}: {}", table, e))?;
    }
  }

  Ok(stats)
}

fn load_legacy_key_if_present() -> Result<Option<[u8; 32]>, String> {
  if !init_legacy_aes256_from_env()? {
    return Ok(None);
  }
  let key_str = std::env::var("AES256_KEY")
    .map_err(|_| "AES256_KEY missing after init".to_string())?;
  let mut key_bytes = [0u8; 32];
  key_bytes.copy_from_slice(key_str.as_bytes());
  Ok(Some(key_bytes))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  let args: Vec<String> = std::env::args().collect();
  let dry_run = args.iter().any(|a| a == "--dry-run");
  let batch_size = args
    .windows(2)
    .find(|w| w[0] == "--batch-size")
    .and_then(|w| w[1].parse::<i64>().ok())
    .filter(|&n| n > 0)
    .unwrap_or(500);

  let _ = dotenvy::from_path(MYSQL_ENV);
  let _ = dotenvy::from_path(MLKEM_AT_REST_ENV);
  let _ = dotenvy::from_path(AES256_KEY_ENV);

  let key_version = init_server_mlkem_keys_from_env()?;
  let legacy_key = load_legacy_key_if_present()?;

  println!(
    "Starting DM ML-KEM-768 migration (dry_run={}, batch_size={}, server_key_version={}, legacy_aes_loaded={})",
    dry_run,
    batch_size,
    key_version,
    legacy_key.is_some()
  );

  let pool = connect_mysql().await?;

  for table in ["dm", "project_dm"] {
    let stats = migrate_table(&pool, table, legacy_key.as_ref(), batch_size, dry_run).await?;
    println!(
      "[{}] scanned={}, migrated={}, already_migrated={}, failed={}",
      table, stats.scanned, stats.migrated, stats.already_migrated, stats.failed
    );
    if stats.failed > 0 {
      return Err(format!("{} rows failed in {}", stats.failed, table).into());
    }
  }

  println!("Migration complete.");
  Ok(())
}
