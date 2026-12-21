use anyhow::{Context, Result};
use sqlx::SqlitePool;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

pub mod csv_import;
mod parser;
pub mod reconcile;
mod watcher;

/// A watched drop folder and the owner it gives the accounts first found in it.
#[derive(Clone)]
struct DropFolder {
    path: PathBuf,
    /// A member id, `joint`, or `None` for the root folder (accounts stay unowned).
    owner: Option<String>,
}

/// The root drop folder plus one folder per member and one for joint accounts. A member
/// whose id can't be a plain folder name gets no folder.
fn drop_folders(drop_dir: &Path, config: &chotu_common::AppConfig) -> Vec<DropFolder> {
    let mut folders = vec![DropFolder {
        path: drop_dir.to_path_buf(),
        owner: None,
    }];
    let owners = config
        .family
        .members
        .iter()
        .map(|member| member.id.as_str())
        .chain([chotu_common::JOINT_OWNER]);
    for owner in owners {
        let plain = !owner.is_empty()
            && owner
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && !owner.eq_ignore_ascii_case("archive");
        if plain {
            folders.push(DropFolder {
                path: drop_dir.join(owner),
                owner: Some(owner.to_string()),
            });
        } else {
            eprintln!("Janitor: member id {owner:?} can't name a drop folder; skipping it.");
        }
    }
    folders
}

/// Main entry point to run the Janitor Agent.
pub async fn run(pool: SqlitePool, config: chotu_common::AppConfig) -> Result<()> {
    println!("Janitor Agent starting up...");

    let default_currency = config.currency().to_string();

    // 1. Resolve watched folders
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let drop_dir = PathBuf::from(home).join("chotu_drop");
    let archive_dir = drop_dir.join("archive");
    let mut folders = drop_folders(&drop_dir, &config);

    println!("Ensuring watch directories exist...");
    for folder in &mut folders {
        tokio::fs::create_dir_all(&folder.path)
            .await
            .with_context(|| format!("Failed to create drop directory: {:?}", folder.path))?;
        // Watcher events carry canonical paths; match folders the same way.
        folder.path = tokio::fs::canonicalize(&folder.path)
            .await
            .with_context(|| format!("Failed to resolve drop directory: {:?}", folder.path))?;
    }
    tokio::fs::create_dir_all(&archive_dir)
        .await
        .with_context(|| format!("Failed to create archive directory: {:?}", archive_dir))?;

    let active_paths = Arc::new(Mutex::new(HashSet::<PathBuf>::new()));
    let spawn_import = |path: PathBuf, owner: Option<String>| {
        let pool = pool.clone();
        let archive_dir = archive_dir.clone();
        let active_paths = active_paths.clone();
        let default_currency = default_currency.clone();
        async move {
            // Track in active_paths to prevent concurrent processing of one file.
            if !active_paths.lock().await.insert(path.clone()) {
                return;
            }
            tokio::spawn(async move {
                if let Err(e) = watcher::wait_for_file_write_completion(&path).await {
                    eprintln!("Error waiting for file stability for {:?}: {:?}", path, e);
                } else if let Err(e) = process_dropped_file(
                    &path,
                    owner.as_deref(),
                    &pool,
                    &archive_dir,
                    &default_currency,
                )
                .await
                {
                    eprintln!("Failed to process file {:?}: {:?}", path, e);
                }
                active_paths.lock().await.remove(&path);
            });
        }
    };

    // 1.5 Scan drop folders for existing files on startup
    for folder in &folders {
        println!(
            "Scanning drop directory for existing files: {:?}",
            folder.path
        );
        if let Ok(mut entries) = tokio::fs::read_dir(&folder.path).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let path = entry.path();
                if path.is_file() {
                    println!("Found existing file on startup: {:?}", path);
                    spawn_import(path, folder.owner.clone()).await;
                }
            }
        }
    }

    // 2. Start notify watcher
    let watched: Vec<PathBuf> = folders.iter().map(|f| f.path.clone()).collect();
    let (_watcher, mut rx) =
        watcher::watch_directories(&watched).context("Failed to start directory watcher")?;
    println!("Watching directories for batch drops: {:?}", watched);

    // 3. Process event stream
    while let Some(event_res) = rx.recv().await {
        let event = match event_res {
            Ok(e) => e,
            Err(e) => {
                eprintln!("Directory watcher error: {:?}", e);
                continue;
            }
        };

        if !watcher::is_file_write_event(&event) {
            continue;
        }

        for path in event.paths {
            // Only files directly inside a watched folder (never the archive).
            let Some(folder) = folders
                .iter()
                .find(|f| path.parent() == Some(f.path.as_path()))
            else {
                continue;
            };
            if !path.is_file() {
                continue;
            }
            println!("File mutation detected: {:?}", path);
            spawn_import(path, folder.owner.clone()).await;
        }
    }

    Ok(())
}

async fn process_dropped_file(
    path: &Path,
    owner: Option<&str>,
    pool: &SqlitePool,
    archive_dir: &Path,
    default_currency: &str,
) -> Result<()> {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("Invalid file name for path {:?}", path))?;

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "csv" => {
            println!("CSV file detected. Initiating parsing: {}", filename);
            let stats = match csv_import::import_csv_file(path, pool, default_currency, owner).await
            {
                Ok(stats) => stats,
                Err(error) => {
                    // Never retry a broken file forever: record why and move it aside.
                    let reason = format!("{error:#}");
                    eprintln!("CSV import failed for {filename}: {reason}");
                    csv_import::record_failed_import(pool, path, owner, &reason)
                        .await
                        .context("Failed to record failed CSV import")?;
                    let failed_dir = archive_dir.with_file_name("failed");
                    tokio::fs::create_dir_all(&failed_dir)
                        .await
                        .with_context(|| format!("Failed to create {failed_dir:?}"))?;
                    watcher::safe_archive_file(path, &failed_dir)
                        .await
                        .context("Failed to move failed CSV file")?;
                    println!("CSV file moved to {failed_dir:?}.");
                    return Ok(());
                }
            };
            println!(
                "Imported {} source rows: {} new transactions, {} overlapping rows, {} metadata updates, {} blank rows, {} non-posted rows skipped.",
                stats.source_rows, stats.inserted, stats.matched, stats.updated, stats.blank_rows,
                stats.non_posted_rows
            );

            // Move to archive
            watcher::safe_archive_file(path, archive_dir)
                .await
                .context("Failed to archive parsed CSV file")?;
            println!("CSV file moved to archive directory.");
        }
        "pdf" | "png" | "jpg" | "jpeg" => {
            println!(
                "Document/Image file detected: {}. Initiating Tier 2 Gemini LLM parsing...",
                filename
            );
            let gemini_key = match std::env::var("GEMINI_API_KEY") {
                Ok(key) if !key.trim().is_empty() => key,
                _ => {
                    eprintln!("GEMINI_API_KEY environment variable not set. Cannot parse document. Logging to pending_documents...");
                    let id = uuid::Uuid::new_v4().to_string();
                    let filepath_str = path.to_string_lossy().to_string();
                    sqlx::query(
                        "INSERT INTO pending_documents (id, filename, filepath, status, received_at) VALUES (?, ?, ?, 'PENDING', ?)"
                    )
                    .bind(&id)
                    .bind(filename)
                    .bind(&filepath_str)
                    .bind(chrono::Utc::now())
                    .execute(pool)
                    .await?;
                    watcher::safe_archive_file(path, archive_dir)
                        .await
                        .context("Failed to archive unparsed document")?;
                    return Ok(());
                }
            };

            let gemini_client = chotu_common::GeminiClient::new(gemini_key);
            match gemini_client.extract_from_document(path).await {
                Ok(extraction) => match extraction.document_type {
                    chotu_common::DroppedDocumentType::Receipt => {
                        if let Some(tx) = extraction.receipt_transaction {
                            match chotu_common::validate_ledger_amount(tx.amount, &tx.currency) {
                                Ok(()) => {
                                    println!(
                                        "Extracted transaction: {} - {} {}",
                                        tx.merchant, tx.amount, tx.currency
                                    );
                                    let id = uuid::Uuid::new_v4().to_string();
                                    sqlx::query(
                                            "INSERT INTO financial_ledger (id, timestamp, amount, currency, institution, merchant, category, source_type) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
                                        )
                                        .bind(&id)
                                        .bind(chrono::Utc::now())
                                        .bind(tx.amount)
                                        .bind(&tx.currency)
                                        .bind("BATCH_DROP")
                                        .bind(&tx.merchant)
                                        .bind(&tx.category)
                                        .bind("BATCH_DROP")
                                        .execute(pool)
                                        .await?;
                                    println!("Saved extracted transaction to financial_ledger.");
                                }
                                Err(reason) => {
                                    println!(
                                        "Skipping receipt commit for {} ({} {}): {}",
                                        tx.merchant, tx.amount, tx.currency, reason
                                    );
                                }
                            }
                        } else {
                            eprintln!("LLM classified document as RECEIPT but no receipt_transaction was populated.");
                        }
                    }
                    chotu_common::DroppedDocumentType::Portfolio => {
                        if let Some(holdings) = extraction.portfolio_holdings {
                            println!("Extracted {} portfolio holdings.", holdings.len());
                            let now = chrono::Utc::now();
                            for h in holdings {
                                let cost_currency = h
                                    .average_cost_currency
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|c| !c.is_empty())
                                    .map(|c| c.to_uppercase());
                                println!(
                                    "Updating holding: {} ({} shares @ average cost ${:.2} {})",
                                    h.ticker,
                                    h.shares_owned,
                                    h.average_cost,
                                    cost_currency.as_deref().unwrap_or("?")
                                );
                                let ticker_upper = h.ticker.to_uppercase();
                                sqlx::query(
                                        "INSERT INTO portfolio_holdings (ticker, shares_owned, average_cost, average_cost_currency, last_updated) \
                                         VALUES (?, ?, ?, ?, ?) \
                                         ON CONFLICT(ticker) DO UPDATE SET \
                                            shares_owned = excluded.shares_owned, \
                                            average_cost = excluded.average_cost, \
                                            average_cost_currency = excluded.average_cost_currency, \
                                            last_updated = excluded.last_updated"
                                    )
                                    .bind(&ticker_upper)
                                    .bind(h.shares_owned)
                                    .bind(h.average_cost)
                                    .bind(&cost_currency)
                                    .bind(now)
                                    .execute(pool)
                                    .await?;
                            }
                            println!("Successfully saved/updated holdings in database.");
                        } else {
                            eprintln!("LLM classified document as PORTFOLIO but no portfolio_holdings were populated.");
                        }
                    }
                },
                Err(e) => {
                    eprintln!(
                        "Failed to extract content from document using Gemini: {:?}",
                        e
                    );
                    let id = uuid::Uuid::new_v4().to_string();
                    let filepath_str = path.to_string_lossy().to_string();
                    sqlx::query(
                        "INSERT INTO pending_documents (id, filename, filepath, status, received_at) VALUES (?, ?, ?, 'PENDING', ?)"
                    )
                    .bind(&id)
                    .bind(filename)
                    .bind(&filepath_str)
                    .bind(chrono::Utc::now())
                    .execute(pool)
                    .await?;
                }
            }

            // Move to archive
            watcher::safe_archive_file(path, archive_dir)
                .await
                .context("Failed to archive processed document")?;
            println!("Document file moved to archive directory.");
        }
        _ => {
            println!("Ignoring file with unsupported extension: {}", filename);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plain_member_and_joint_get_a_drop_folder() {
        let mut config = chotu_common::AppConfig::default();
        let mut odd = config.family.members[0].clone();
        odd.id = "../escape".into();
        config.family.members.push(odd);
        let root = Path::new("/drop");
        let folders: Vec<(PathBuf, Option<String>)> = drop_folders(root, &config)
            .into_iter()
            .map(|f| (f.path, f.owner))
            .collect();
        assert_eq!(
            folders,
            [
                (root.to_path_buf(), None),
                (root.join("alex"), Some("alex".into())),
                (root.join("joint"), Some("joint".into())),
            ]
        );
    }
}
