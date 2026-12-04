use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::collections::{HashSet, HashMap};
use crate::{extract_hashtags, models::*, utils::*};

pub async fn acknowledged_post_ids_for_user(pool: &MySqlPool, viewer_uid: Option<i64>, post_ids: &[String]) -> HashSet<String> {
  let Some(uid) = viewer_uid else {
    return HashSet::new();
  };

  if post_ids.is_empty() {
    return HashSet::new();
  }

  let placeholders = vec!["?"; post_ids.len()].join(", ");
  let sql = format!(
    "SELECT postid FROM post_ack WHERE ib_uid = ? AND postid IN ({})",
    placeholders
  );

  let mut query = sqlx::query_scalar::<_, String>(&sql).bind(uid);
  for post_id in post_ids {
    query = query.bind(post_id);
  }

  match query.fetch_all(pool).await {
    Ok(rows) => rows.into_iter().collect(),
    Err(_) => HashSet::new(),
  }
}
pub async fn create_db_pool() -> Result<MySqlPool, sqlx::Error> {
  let mysql_host = std::env::var("MYSQL_HOST")
    .unwrap_or_else(|_| String::from("localhost"));
  let mysql_port = std::env::var("MYSQL_PORT")
    .ok()
    .and_then(|value| value.parse::<u16>().ok())
    .unwrap_or(3306);
  let mysql_password = std::env::var("MYSQL_PASSWORD")
    .expect("Missing MYSQL_PASSWORD in environment file or shell");
  let mysql_user = std::env::var("MYSQL_USER")
    .expect("Missing MYSQL_USER in environment file or shell");
  let mysql_database = std::env::var("MYSQL_DATABASE")
    .map(|db| db.trim_end_matches(';').to_string())
    .expect("Missing MYSQL_DATABASE in environment file or shell");

  let server_options = sqlx::mysql::MySqlConnectOptions::new()
    .host(&mysql_host)
    .port(mysql_port)
    .username(&mysql_user)
    .password(&mysql_password);

  // Bootstrap the database itself before connecting with a selected schema.
  let bootstrap_pool = MySqlPoolOptions::new()
    .max_connections(1)
    .connect_with(server_options.clone())
    .await?;

  let safe_database_name = mysql_database.replace('`', "");
  let create_database_sql = format!(
    "CREATE DATABASE IF NOT EXISTS `{}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
    safe_database_name
  );

  sqlx::query(&create_database_sql)
    .execute(&bootstrap_pool)
    .await?;

  drop(bootstrap_pool);

  MySqlPoolOptions::new()
    .max_connections(5)
    .connect_with(server_options.database(&mysql_database))
    .await
}
async fn column_exists(pool: &MySqlPool, table: &str, column: &str) -> Result<bool, sqlx::Error> {
  let count = sqlx::query_scalar::<_, i64>(
    "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ?",
  )
  .bind(table)
  .bind(column)
  .fetch_one(pool)
  .await?;
  Ok(count > 0)
}

async fn index_exists(pool: &MySqlPool, table: &str, index: &str) -> Result<bool, sqlx::Error> {
  let count = sqlx::query_scalar::<_, i64>(
    "SELECT COUNT(*) FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND INDEX_NAME = ?",
  )
  .bind(table)
  .bind(index)
  .fetch_one(pool)
  .await?;
  Ok(count > 0)
}

async fn ensure_mediumblob_column(pool: &MySqlPool, table: &str, column: &str) -> Result<(), sqlx::Error> {
  let data_type = sqlx::query_scalar::<_, String>(
    "SELECT LOWER(DATA_TYPE) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ? LIMIT 1",
  )
  .bind(table)
  .bind(column)
  .fetch_optional(pool)
  .await?;

  if data_type.as_deref() != Some("mediumblob") {
    let sql = format!("ALTER TABLE {} MODIFY COLUMN {} MEDIUMBLOB NOT NULL", table, column);
    sqlx::query(&sql).execute(pool).await?;
  }
  Ok(())
}

pub async fn ensure_database_schema(pool: &MySqlPool) -> Result<(), sqlx::Error> {
  sqlx::query(
    "CREATE TABLE IF NOT EXISTS user (ib_uid VARCHAR(64) PRIMARY KEY, username VARCHAR(255) NOT NULL, followers TEXT NOT NULL, total_acknowledgments BIGINT NOT NULL DEFAULT 0)",
  )
  .execute(pool)
  .await?;

  let total_acknowledgments_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'user' AND COLUMN_NAME = 'total_acknowledgments'"
    )
    .fetch_one(pool)
    .await?;

  if total_acknowledgments_exists == 0 {
    sqlx::query("ALTER TABLE user ADD COLUMN total_acknowledgments BIGINT NOT NULL DEFAULT 0")
      .execute(pool)
      .await?;
  }

  // Add Full-Text Index to user table if it doesn't exist
  let _ = sqlx::query("ALTER TABLE user ADD FULLTEXT INDEX ft_username (username)")
    .execute(pool)
    .await;

  let pinned_postid_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'user' AND COLUMN_NAME = 'pinned_postid'"
    )
    .fetch_one(pool)
    .await?;

  if pinned_postid_exists == 0 {
    sqlx::query("ALTER TABLE user ADD COLUMN pinned_postid VARCHAR(64) NULL")
      .execute(pool)
      .await?;
  }

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS pro (ib_uid BIGINT PRIMARY KEY, github VARCHAR(255) NOT NULL, ibp TEXT NOT NULL, pro TEXT NOT NULL, services TEXT NOT NULL, location TEXT NOT NULL, website TEXT NOT NULL)",
  )
  .execute(pool)
  .await?;

  // Add Full-Text Index to pro table
  let _ = sqlx::query("ALTER TABLE pro ADD FULLTEXT INDEX ft_pro_search (ibp, pro, services, location, website, github)")
    .execute(pool)
    .await;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS post (ib_uid BIGINT NOT NULL, postid VARCHAR(64) PRIMARY KEY, parentid VARCHAR(64) NOT NULL DEFAULT '', post VARCHAR(4096) NOT NULL, timestamp TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, acknowledged_count BIGINT NOT NULL DEFAULT 0, INDEX idx_post_uid_time (ib_uid, timestamp), INDEX idx_post_parentid (parentid))",
  )
  .execute(pool)
  .await?;

  let ack_column_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'post' AND COLUMN_NAME = 'acknowledged_count'"
    )
    .fetch_one(pool)
    .await?;

  if ack_column_exists == 0 {
    sqlx::query("ALTER TABLE post ADD COLUMN acknowledged_count BIGINT NOT NULL DEFAULT 0")
      .execute(pool)
      .await?;
  }

  // Add Full-Text Index to post table
  let _ = sqlx::query("ALTER TABLE post ADD FULLTEXT INDEX ft_post (post)")
    .execute(pool)
    .await;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS dm (id BIGINT PRIMARY KEY AUTO_INCREMENT, sender_uid BIGINT NOT NULL, recipient_uid BIGINT NOT NULL, message MEDIUMBLOB NOT NULL, encryption_version TINYINT NOT NULL DEFAULT 1, server_key_version SMALLINT NOT NULL DEFAULT 1, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, read_at TIMESTAMP NULL DEFAULT NULL, INDEX idx_dm_recipient_read (recipient_uid, read_at), INDEX idx_dm_pair_time (sender_uid, recipient_uid, created_at), INDEX idx_dm_key_rotation (server_key_version, encryption_version))",
  )
  .execute(pool)
  .await?;

  ensure_mediumblob_column(pool, "dm", "message").await?;
  if !column_exists(pool, "dm", "encryption_version").await? {
    sqlx::query("ALTER TABLE dm ADD COLUMN encryption_version TINYINT NOT NULL DEFAULT 1")
      .execute(pool)
      .await?;
  }
  if !column_exists(pool, "dm", "server_key_version").await? {
    sqlx::query("ALTER TABLE dm ADD COLUMN server_key_version SMALLINT NOT NULL DEFAULT 1")
      .execute(pool)
      .await?;
  }
  if !index_exists(pool, "dm", "idx_dm_key_rotation").await? {
    sqlx::query("ALTER TABLE dm ADD INDEX idx_dm_key_rotation (server_key_version, encryption_version)")
      .execute(pool)
      .await?;
  }

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS post_tag (id BIGINT PRIMARY KEY AUTO_INCREMENT, postid VARCHAR(64) NOT NULL, tag VARCHAR(64) NOT NULL, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE KEY uniq_post_tag (postid, tag), INDEX idx_post_tag_created (created_at), INDEX idx_post_tag_tag (tag), INDEX idx_post_tag_postid (postid))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS project_profile (id BIGINT PRIMARY KEY AUTO_INCREMENT, ib_uid BIGINT NOT NULL, project VARCHAR(255) NOT NULL, description TEXT NOT NULL, languages VARCHAR(255) NOT NULL, reinforcements VARCHAR(9999), reinforcements_request BOOLEAN DEFAULT FALSE, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, INDEX idx_project_profile_uid_time (ib_uid, updated_at))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS project_dm (id BIGINT PRIMARY KEY AUTO_INCREMENT, project_id BIGINT NOT NULL, sender_uid BIGINT NOT NULL, message MEDIUMBLOB NOT NULL, encryption_version TINYINT NOT NULL DEFAULT 1, server_key_version SMALLINT NOT NULL DEFAULT 1, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, INDEX idx_project_dm_time (project_id, created_at))",
  )
  .execute(pool)
  .await?;

  ensure_mediumblob_column(pool, "project_dm", "message").await?;
  if !column_exists(pool, "project_dm", "encryption_version").await? {
    sqlx::query("ALTER TABLE project_dm ADD COLUMN encryption_version TINYINT NOT NULL DEFAULT 1")
      .execute(pool)
      .await?;
  }
  if !column_exists(pool, "project_dm", "server_key_version").await? {
    sqlx::query("ALTER TABLE project_dm ADD COLUMN server_key_version SMALLINT NOT NULL DEFAULT 1")
      .execute(pool)
      .await?;
  }

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS project_dm_keys (message_id BIGINT NOT NULL, recipient_uid BIGINT NOT NULL, key_id BIGINT NOT NULL, kem_ciphertext VARBINARY(1088) NOT NULL, wrapped_cek VARBINARY(48) NOT NULL, PRIMARY KEY (message_id, recipient_uid), INDEX idx_project_dm_keys_recipient (recipient_uid))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS user_pq_keys (id BIGINT PRIMARY KEY AUTO_INCREMENT, ib_uid BIGINT NOT NULL, algorithm VARCHAR(32) NOT NULL DEFAULT 'ML-KEM-768', public_key VARBINARY(1184) NOT NULL, encrypted_private_key MEDIUMBLOB NULL, kdf_salt VARBINARY(32) NULL, kdf_params VARCHAR(128) NULL, private_key_nonce VARBINARY(12) NULL, is_active BOOLEAN NOT NULL DEFAULT TRUE, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, revoked_at TIMESTAMP NULL DEFAULT NULL, INDEX idx_user_pq_keys_uid_active (ib_uid, is_active))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS project_dm_read (project_id BIGINT NOT NULL, ib_uid BIGINT NOT NULL, last_read_message_id BIGINT NOT NULL, PRIMARY KEY (project_id, ib_uid))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS push_subscriptions (id BIGINT PRIMARY KEY AUTO_INCREMENT, ib_uid BIGINT NOT NULL, endpoint VARCHAR(1024) NOT NULL, p256dh VARCHAR(255) NOT NULL, auth VARCHAR(255) NOT NULL, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE KEY uniq_push_sub (ib_uid, endpoint(255)), INDEX idx_push_sub_uid (ib_uid))",
  )
  .execute(pool)
  .await?;

  // Add reinforcements columns if they don't exist
  let _ = sqlx::query(
    "ALTER TABLE project_profile ADD COLUMN reinforcements VARCHAR(9999) DEFAULT NULL",
  )
  .execute(pool)
  .await;

  let _ = sqlx::query(
    "ALTER TABLE project_profile ADD COLUMN reinforcements_request BOOLEAN DEFAULT FALSE",
  )
  .execute(pool)
  .await;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS advert_image (imageid BIGINT PRIMARY KEY AUTO_INCREMENT, imagepath VARCHAR(1024) NOT NULL, url VARCHAR(2048) NOT NULL, owner_uid BIGINT NOT NULL DEFAULT 0, owner_username VARCHAR(255) NOT NULL DEFAULT '', paypal_order_id VARCHAR(128) NULL, payment_status VARCHAR(32) NOT NULL DEFAULT 'pending', clicks BIGINT NOT NULL DEFAULT 0, views BIGINT NOT NULL DEFAULT 0, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP)",
  )
  .execute(pool)
  .await?;

  let owner_uid_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'advert_image' AND COLUMN_NAME = 'owner_uid'"
    )
    .fetch_one(pool)
    .await?;
  if owner_uid_exists == 0 {
    sqlx::query("ALTER TABLE advert_image ADD COLUMN owner_uid BIGINT NOT NULL DEFAULT 0")
      .execute(pool)
      .await?;
  }

  let is_active_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'advert_image' AND COLUMN_NAME = 'is_active'"
    )
    .fetch_one(pool)
    .await?;

  if is_active_exists == 0 {
    sqlx::query("ALTER TABLE advert_image ADD COLUMN is_active BOOLEAN NOT NULL DEFAULT TRUE")
      .execute(pool)
      .await?;
  }

  let owner_username_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'advert_image' AND COLUMN_NAME = 'owner_username'"
    )
    .fetch_one(pool)
    .await?;
  if owner_username_exists == 0 {
    sqlx::query("ALTER TABLE advert_image ADD COLUMN owner_username VARCHAR(255) NOT NULL DEFAULT ''")
      .execute(pool)
      .await?;
  }

  let paypal_order_id_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'advert_image' AND COLUMN_NAME = 'paypal_order_id'"
    )
    .fetch_one(pool)
    .await?;
  if paypal_order_id_exists == 0 {
    sqlx::query("ALTER TABLE advert_image ADD COLUMN paypal_order_id VARCHAR(128) NULL")
      .execute(pool)
      .await?;
  }

  let payment_status_exists = sqlx::query_scalar::<_, i64>(
      "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'advert_image' AND COLUMN_NAME = 'payment_status'"
    )
    .fetch_one(pool)
    .await?;
  if payment_status_exists == 0 {
    sqlx::query("ALTER TABLE advert_image ADD COLUMN payment_status VARCHAR(32) NOT NULL DEFAULT 'pending'")
      .execute(pool)
      .await?;
  }

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS user_blocks (blocker_uid BIGINT NOT NULL, blocked_uid BIGINT NOT NULL, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY (blocker_uid, blocked_uid), INDEX idx_blocked (blocked_uid))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS banned_user (ib_uid BIGINT PRIMARY KEY, username VARCHAR(255) NOT NULL, banned_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP)",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS poll_post (postid VARCHAR(64) PRIMARY KEY, option_1 VARCHAR(255) NOT NULL, option_2 VARCHAR(255) NOT NULL, option_3 VARCHAR(255), option_4 VARCHAR(255))",
  )
  .execute(pool)
  .await?;

  sqlx::query(
    "CREATE TABLE IF NOT EXISTS poll_vote (postid VARCHAR(64) NOT NULL, ib_uid BIGINT NOT NULL, option_index TINYINT NOT NULL, PRIMARY KEY (postid, ib_uid))",
  )
  .execute(pool)
  .await?;

  Ok(())
}
pub async fn replace_post_tags(pool: &MySqlPool, postid: &str, post_text: &str) -> Result<(), sqlx::Error> {
  sqlx::query("DELETE FROM post_tag WHERE postid = ?")
    .bind(postid)
    .execute(pool)
    .await?;

  let tags = extract_hashtags(post_text);

  for tag in tags {
    sqlx::query("INSERT INTO post_tag (postid, tag, created_at) VALUES (?, ?, NOW())")
      .bind(postid)
      .bind(tag)
      .execute(pool)
      .await?;
  }

  Ok(())
}
pub async fn remove_post_tags(pool: &MySqlPool, postid: &str) -> Result<(), sqlx::Error> {
  sqlx::query("DELETE FROM post_tag WHERE postid = ?")
    .bind(postid)
    .execute(pool)
    .await?;

  Ok(())
}
pub async fn remove_post_acks(pool: &MySqlPool, postid: &str) -> Result<(), sqlx::Error> {
  sqlx::query("DELETE FROM post_ack WHERE postid = ?")
    .bind(postid)
    .execute(pool)
    .await?;

  Ok(())
}
pub async fn backfill_recent_post_tags(pool: &MySqlPool) -> Result<(), sqlx::Error> {
  let rows = sqlx::query_as::<_, RecentPostTagBackfillRow>(
      "SELECT postid, post FROM post WHERE `timestamp` >= (NOW() - INTERVAL 1 DAY)"
    )
    .fetch_all(pool)
    .await?;

  for row in rows {
    replace_post_tags(pool, &row.postid, &row.post).await?;
  }

  Ok(())
}

pub async fn lookup_profile_terms_by_uid(state: &AppState, uid: i64) -> Option<String> {
  let row = sqlx::query_as::<_, ProRow>(
      "SELECT ibp, pro, location, services, website, github FROM pro WHERE ib_uid = ? LIMIT 1"
    )
    .bind(uid)
    .fetch_optional(&state.db_pool)
    .await
    .ok()
    .flatten()?;

  let combined = format!("{} {}", row.pro, row.ibp);
  Some(combined.trim().to_string())
}
pub async fn lookup_following_usernames(state: &AppState, session_uid: Option<i64>) -> HashSet<String> {
  let Some(uid) = session_uid else {
    return HashSet::new();
  };

  let session_username = match sqlx::query_as::<_, SessionUserRow>(
    "SELECT username FROM user WHERE CONVERT(ib_uid USING utf8mb4) COLLATE utf8mb4_unicode_ci = ? LIMIT 1",
  )
  .bind(uid.to_string())
  .fetch_optional(&state.db_pool)
  .await
  {
    Ok(Some(row)) if !row.username.trim().is_empty() => row.username,
    _ => return HashSet::new(),
  };

  let token = format!("%{}%", escape_mysql_like_token(&session_username.to_lowercase()));
  let candidate_rows = match sqlx::query_as::<_, FollowLookupRow>(
    "SELECT username, COALESCE(followers, '') AS followers FROM user WHERE LOWER(COALESCE(followers, '')) LIKE ? ESCAPE '\\\\'",
  )
  .bind(token)
  .fetch_all(&state.db_pool)
  .await
  {
    Ok(rows) => rows,
    Err(_) => return HashSet::new(),
  };

  let mut followed = HashSet::new();
  for row in candidate_rows {
    let is_followed = row
      .followers
      .split(',')
      .map(|value| value.trim())
      .filter(|value| !value.is_empty())
      .any(|value| value.eq_ignore_ascii_case(&session_username));

    if is_followed {
      followed.insert(row.username.to_lowercase());
    }
  }

  followed
}
pub async fn lookup_follower_usernames(state: &AppState, session_uid: Option<i64>) -> HashSet<String> {
  let Some(uid) = session_uid else {
    return HashSet::new();
  };

  let session_row = match sqlx::query_as::<_, FollowLookupRow>(
    "SELECT username, COALESCE(followers, '') AS followers FROM user WHERE CONVERT(ib_uid USING utf8mb4) COLLATE utf8mb4_unicode_ci = ? LIMIT 1",
  )
  .bind(uid.to_string())
  .fetch_optional(&state.db_pool)
  .await
  {
    Ok(Some(row)) => row,
    _ => return HashSet::new(),
  };

  session_row
    .followers
    .split(',')
    .map(|value| value.trim())
    .filter(|value| !value.is_empty())
    .map(|value| value.to_lowercase())
    .collect()
}
pub async fn load_project_profile_ack_map(state: &AppState, usernames: &HashSet<String>) -> HashMap<String, i64> {
  let mut ack_map = HashMap::new();

  for username in usernames {
    let normalized = username.trim().to_ascii_lowercase();
    if normalized.is_empty() || ack_map.contains_key(&normalized) {
      continue;
    }

    if let Ok(Some(row)) = sqlx::query_as::<_, UserHoverLookupRow>(
      "SELECT CONVERT(ib_uid USING utf8mb4) AS ib_uid, username, COALESCE(followers, '') AS followers, COALESCE(total_acknowledgments, 0) AS total_acknowledgments FROM user WHERE LOWER(username) = LOWER(?) LIMIT 1",
    )
    .bind(username)
    .fetch_optional(&state.db_pool)
    .await
    {
      ack_map.insert(normalized, row.total_acknowledgments);
    }
  }

  ack_map
}
pub async fn lookup_user_by_username(state: &AppState, username: &str) -> Result<Option<(i64, String)>, sqlx::Error> {
  let row = sqlx::query_as::<_, MessageUserLookupRow>(
      "SELECT CONVERT(ib_uid USING utf8mb4) AS ib_uid, username FROM user WHERE LOWER(username) = LOWER(?) LIMIT 1"
    )
    .bind(username)
    .fetch_optional(&state.db_pool)
    .await?;

  let parsed = row.and_then(|r| r.ib_uid.parse::<i64>().ok().map(|uid| (uid, r.username)));
  Ok(parsed)
}

pub async fn is_blocked(state: &AppState, uid1: Option<i64>, uid2: Option<i64>) -> bool {
  let (Some(u1), Some(u2)) = (uid1, uid2) else {
    return false;
  };

  if u1 == u2 {
    return false;
  }

  let result = sqlx::query_scalar::<_, i64>(
    "SELECT 1 FROM user_blocks WHERE (blocker_uid = ? AND blocked_uid = ?) OR (blocker_uid = ? AND blocked_uid = ?) LIMIT 1"
  )
  .bind(u1)
  .bind(u2)
  .bind(u2)
  .bind(u1)
  .fetch_optional(&state.db_pool)
  .await;

  match result {
    Ok(Some(_)) => true,
    _ => false,
  }
}

pub async fn load_inbox_contacts(
  state: &AppState,
  ib_uid: i64,
  ib_user: &str,
) -> Result<Vec<String>, String> {
  let followers_row = sqlx::query_as::<_, FollowLookupRow>(
      "SELECT username, COALESCE(followers, '') AS followers FROM user WHERE LOWER(username) = LOWER(?) LIMIT 1"
    )
    .bind(ib_user)
    .fetch_optional(&state.db_pool)
    .await
    .map_err(|e| format!("Inbox followers lookup failed: {}", e))?;

  let mut inbox_users: Vec<String> = followers_row
    .as_ref()
    .map(|row| {
      row
        .followers
        .split(',')
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .collect()
    })
    .unwrap_or_default();

  let conversation_rows = sqlx::query_as::<_, ConversationUsernameRow>(
      "SELECT DISTINCT CAST(COALESCE(CONVERT(counter.username USING utf8mb4), '') AS CHAR CHARACTER SET utf8mb4) AS username FROM dm AS dm LEFT JOIN user AS counter ON CONVERT(counter.ib_uid USING utf8mb4) COLLATE utf8mb4_unicode_ci = CAST(CASE WHEN dm.sender_uid = ? THEN dm.recipient_uid ELSE dm.sender_uid END AS CHAR CHARACTER SET utf8mb4) COLLATE utf8mb4_unicode_ci WHERE dm.sender_uid = ? OR dm.recipient_uid = ?"
    )
    .bind(ib_uid)
    .bind(ib_uid)
    .bind(ib_uid)
    .fetch_all(&state.db_pool)
    .await
    .map_err(|e| format!("Inbox conversation lookup failed: {}", e))?;

  for row in conversation_rows {
    let username = row.username.trim();
    if username.is_empty() {
      continue;
    }

    if !inbox_users.iter().any(|existing| existing.eq_ignore_ascii_case(username)) {
      inbox_users.push(username.to_string());
    }
  }

  let blocked_usernames = sqlx::query_scalar::<_, String>(
    "SELECT CAST(COALESCE(CONVERT(username USING utf8mb4), '') AS CHAR CHARACTER SET utf8mb4) FROM user WHERE CONVERT(ib_uid USING utf8mb4) COLLATE utf8mb4_unicode_ci IN (SELECT CAST(CASE WHEN blocker_uid = ? THEN blocked_uid ELSE blocker_uid END AS CHAR CHARACTER SET utf8mb4) COLLATE utf8mb4_unicode_ci FROM user_blocks WHERE blocker_uid = ? OR blocked_uid = ?)"
  )
  .bind(ib_uid)
  .bind(ib_uid)
  .bind(ib_uid)
  .fetch_all(&state.db_pool)
  .await
  .unwrap_or_default();

  inbox_users.retain(|u| !blocked_usernames.iter().any(|b| b.eq_ignore_ascii_case(u)));

  Ok(inbox_users)
}

pub async fn fetch_polls_for_posts(
  state: &AppState,
  post_ids: &[String],
  session_uid: Option<i64>,
) -> HashMap<String, PollData> {
  if post_ids.is_empty() {
    return HashMap::new();
  }

  let placeholders = vec!["?"; post_ids.len()].join(", ");
  let sql = format!(
    "SELECT postid, option_1, option_2, option_3, option_4 FROM poll_post WHERE postid IN ({})",
    placeholders
  );

  let mut query = sqlx::query_as::<_, PollPostRow>(&sql);
  for post_id in post_ids {
    query = query.bind(post_id);
  }

  let Ok(poll_posts) = query.fetch_all(&state.db_pool).await else {
    return HashMap::new();
  };

  if poll_posts.is_empty() {
    return HashMap::new();
  }

  let sql_votes = format!(
    "SELECT postid, option_index, COUNT(*) as vote_count FROM poll_vote WHERE postid IN ({}) GROUP BY postid, option_index",
    placeholders
  );

  let mut query_votes = sqlx::query_as::<_, PollVoteRow>(&sql_votes);
  for post_id in post_ids {
    query_votes = query_votes.bind(post_id);
  }

  let mut vote_counts: HashMap<(String, i8), i64> = HashMap::new();
  if let Ok(votes) = query_votes.fetch_all(&state.db_pool).await {
    for vote in votes {
      vote_counts.insert((vote.postid, vote.option_index), vote.vote_count);
    }
  }

  let mut user_votes: HashMap<String, i8> = HashMap::new();
  if let Some(uid) = session_uid {
    let sql_user_votes = format!(
      "SELECT postid, option_index FROM poll_vote WHERE ib_uid = ? AND postid IN ({})",
      placeholders
    );

    let mut query_user_votes = sqlx::query_as::<_, UserVoteRow>(&sql_user_votes).bind(uid);
    for post_id in post_ids {
      query_user_votes = query_user_votes.bind(post_id);
    }

    if let Ok(uvotes) = query_user_votes.fetch_all(&state.db_pool).await {
      for uvote in uvotes {
        user_votes.insert(uvote.postid, uvote.option_index);
      }
    }
  }

  let mut result_map = HashMap::new();
  for poll_post in poll_posts {
    let mut options = Vec::new();
    let mut total_votes = 0;

    let op1_votes = *vote_counts.get(&(poll_post.postid.clone(), 1)).unwrap_or(&0);
    total_votes += op1_votes;
    options.push((poll_post.option_1, op1_votes));

    let op2_votes = *vote_counts.get(&(poll_post.postid.clone(), 2)).unwrap_or(&0);
    total_votes += op2_votes;
    options.push((poll_post.option_2, op2_votes));

    if let Some(op3) = poll_post.option_3 {
      let op3_votes = *vote_counts.get(&(poll_post.postid.clone(), 3)).unwrap_or(&0);
      total_votes += op3_votes;
      options.push((op3, op3_votes));
    }

    if let Some(op4) = poll_post.option_4 {
      let op4_votes = *vote_counts.get(&(poll_post.postid.clone(), 4)).unwrap_or(&0);
      total_votes += op4_votes;
      options.push((op4, op4_votes));
    }

    let mut option_stats = Vec::new();
    for (text, count) in options {
      let percentage = if total_votes > 0 {
        (count as f64 / total_votes as f64) * 100.0
      } else {
        0.0
      };
      option_stats.push(PollOptionStats {
        text,
        vote_count: count,
        percentage,
      });
    }

    let user_vote = user_votes.get(&poll_post.postid).copied();

    result_map.insert(
      poll_post.postid.clone(),
      PollData {
        postid: poll_post.postid,
        options: option_stats,
        total_votes,
        user_vote_index: user_vote.map(|v| v as u8),
      },
    );
  }

  result_map
}
