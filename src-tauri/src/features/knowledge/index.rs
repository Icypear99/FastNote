use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::features::providers;
use crate::state::AppState;
use crate::utils::{new_id, now};

use super::models::{IndexDocument, IndexSettings};
use super::repository::{claim_next_job, job_status};
use super::sidecar::{extract_document, ExtractManifest, ExtractPage};
use super::sources;

#[derive(Debug, Clone)]
struct Chunk {
    id: String,
    index: i64,
    content: String,
    heading: String,
    page_number: Option<i64>,
    slide_number: Option<i64>,
    source: String,
    token_count: i64,
}

pub(crate) fn init_index_db(path: &Path) -> Result<(), String> {
    let conn = Connection::open(path).map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA journal_mode=WAL;
      CREATE TABLE IF NOT EXISTS knowledge_index_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL,updated_at TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS knowledge_chunks(
        id TEXT PRIMARY KEY,generation_id TEXT NOT NULL,knowledge_base_id TEXT NOT NULL,document_id TEXT NOT NULL,
        document_version_id TEXT NOT NULL,chunk_index INTEGER NOT NULL,heading_path TEXT NOT NULL DEFAULT '',page_number INTEGER,
        slide_number INTEGER,region_json TEXT NOT NULL DEFAULT '{}',content TEXT NOT NULL,content_source TEXT NOT NULL DEFAULT 'text',
        token_count INTEGER NOT NULL DEFAULT 0,is_active INTEGER NOT NULL DEFAULT 1,created_at TEXT NOT NULL);
      CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_scope ON knowledge_chunks(knowledge_base_id,generation_id,document_id,is_active);
      CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_chunks_fts USING fts5(chunk_id UNINDEXED,knowledge_base_id UNINDEXED,generation_id UNINDEXED,document_id UNINDEXED,content,tokenize='trigram');").map_err(|e|e.to_string())?;
    Ok(())
}

pub(crate) fn start_index_workers(state: AppState) {
    if let Ok(conn) = Connection::open(&state.db_path) {
        let _ = recover_interrupted_jobs(&conn);
    }
    let stop = Arc::new(AtomicBool::new(false));
    for _ in 0..2 {
        let state = state.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let claimed = (|| {
                    let mut conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
                    claim_next_job(&mut conn)
                })();
                match claimed {
                    Ok(Some((job, document, settings))) => {
                        if let Err(error) = tauri::async_runtime::block_on(process_job(
                            &state, &job, &document, &settings,
                        )) {
                            let _ = fail_job(&state, &job, &document.id, &error);
                        }
                    }
                    Ok(None) => std::thread::sleep(Duration::from_secs(2)),
                    Err(_) => std::thread::sleep(Duration::from_secs(5)),
                }
            }
        });
    }
    let watch_state = state;
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let _ = sources::rescan_watched(&watch_state);
    });
}

fn recover_interrupted_jobs(conn: &Connection) -> Result<usize, String> {
    conn.execute(
        "UPDATE knowledge_index_jobs SET status=CASE WHEN cancel_requested=1 THEN 'cancelled' ELSE 'pending' END,
         progress=CASE WHEN cancel_requested=1 THEN progress ELSE 0 END,
         error_message=CASE WHEN cancel_requested=1 THEN error_message ELSE '应用重启后自动恢复任务' END,
         started_at=CASE WHEN cancel_requested=1 THEN started_at ELSE NULL END,
         finished_at=CASE WHEN cancel_requested=1 THEN ?1 ELSE NULL END,updated_at=?1
         WHERE status='processing'",
        params![now()],
    )
    .map_err(|e| e.to_string())
}

async fn process_job(
    state: &AppState,
    job_id: &str,
    document: &IndexDocument,
    settings: &IndexSettings,
) -> Result<(), String> {
    let (mut manifest, manifest_path) = extract_document(
        Path::new(&document.source_path),
        &state.knowledge_cache_root,
        job_id,
    )?;
    {
        let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
        job_status(&conn, job_id, "processing", 30, None)?;
        let cancelled: i64 = conn
            .query_row(
                "SELECT cancel_requested FROM knowledge_index_jobs WHERE id=?1",
                params![job_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if cancelled == 1 {
            job_status(&conn, job_id, "cancelled", 30, None)?;
            return Ok(());
        }
    }
    let mut vision_model_id = None;
    let extracted_chars = manifest
        .pages
        .iter()
        .map(|page| page.text.trim().chars().count())
        .sum::<usize>();
    if is_image_path(Path::new(&document.source_path)) && extracted_chars < 80 {
        let (model_id, accepted) = {
            let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
            conn.query_row(
                "SELECT (SELECT provider_model_id FROM ai_model_defaults WHERE model_role='vision'), remote_processing_accepted FROM knowledge_bases WHERE id=?1",
                params![document.knowledge_base_id],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)? == 1)),
            )
            .map_err(|e| e.to_string())?
        };
        if let Some(model_id) = model_id {
            if !accepted {
                return Err(
                    "首次使用远程 Vision 前，请在知识库设置中确认图片会发送给服务商".into(),
                );
            }
            let description = providers::vision_describe(
                &state.db_path,
                &model_id,
                Path::new(&document.source_path),
            )
            .await?;
            manifest.pages.push(ExtractPage {
                text: description,
                page_number: Some(1),
                slide_number: None,
                heading: Some("视觉模型描述".into()),
                source: "vision_description".into(),
                regions: serde_json::json!({}),
            });
            manifest.parser_name = format!("{}+vision", manifest.parser_name);
            std::fs::write(
                &manifest_path,
                serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            vision_model_id = Some(model_id);
        } else if manifest.parser_name == "ocr-unavailable" {
            return Err("图片 OCR 模型尚未安装，且未配置默认视觉模型".into());
        }
    }

    let chunks = chunk_manifest(&manifest, settings.chunk_size, settings.chunk_overlap);
    if chunks.is_empty() {
        return Err("文档未提取到可索引文本".into());
    }
    let version_id = new_id();
    {
        let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO knowledge_document_versions (id,document_id,content_hash,parser_name,manifest_path,page_count,vision_model_id,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",params![version_id,document.id,document.content_hash,manifest.parser_name,manifest_path,manifest.page_count as i64,vision_model_id,now()]).map_err(|e|e.to_string())?;
        job_status(&conn, job_id, "processing", 45, None)?;
    }

    let (generation_id, vector_table, vectors) =
        if let Some(model_id) = &settings.embedding_model_id {
            let mut conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
            let accepted: i64 = conn
                .query_row(
                    "SELECT remote_processing_accepted FROM knowledge_bases WHERE id=?1",
                    params![document.knowledge_base_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if accepted != 1 {
                return Err(
                    "首次使用远程 Embedding 前，请在知识库设置中确认文档片段会发送给服务商".into(),
                );
            }
            let texts = chunks
                .iter()
                .map(|chunk| chunk.content.clone())
                .collect::<Vec<_>>();
            let mut all_vectors = Vec::with_capacity(texts.len());
            for batch in texts.chunks(32) {
                all_vectors.extend(providers::embed_texts(&state.db_path, model_id, batch).await?);
            }
            let dimensions = all_vectors
                .first()
                .map(Vec::len)
                .ok_or_else(|| "Embedding 未返回向量".to_string())?;
            if all_vectors.iter().any(|item| item.len() != dimensions) {
                return Err("Embedding 返回了不一致的向量维度".into());
            }
            let (generation, table) = ensure_generation(
                &mut conn,
                &document.knowledge_base_id,
                model_id,
                dimensions as i64,
            )?;
            (generation, Some(table), Some(all_vectors))
        } else {
            (
                format!("keyword-{}", document.knowledge_base_id),
                None,
                None,
            )
        };

    let mut index_conn =
        Connection::open(&state.knowledge_index_path).map_err(|e| e.to_string())?;
    let transaction = index_conn.transaction().map_err(|e| e.to_string())?;
    transaction
        .execute(
            "UPDATE knowledge_chunks SET is_active=0 WHERE document_id=?1 AND is_active=1",
            params![document.id],
        )
        .map_err(|e| e.to_string())?;
    if let Some(table) = &vector_table {
        transaction.execute_batch(&format!("CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING vec0(chunk_id TEXT PRIMARY KEY,embedding float[{}]);",vectors.as_ref().and_then(|v|v.first()).map(Vec::len).unwrap_or(0))).map_err(|e|e.to_string())?;
    }
    for (position, chunk) in chunks.iter().enumerate() {
        transaction.execute("INSERT INTO knowledge_chunks (id,generation_id,knowledge_base_id,document_id,document_version_id,chunk_index,heading_path,page_number,slide_number,content,content_source,token_count,is_active,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,1,?13)",params![chunk.id,generation_id,document.knowledge_base_id,document.id,version_id,chunk.index,chunk.heading,chunk.page_number,chunk.slide_number,chunk.content,chunk.source,chunk.token_count,now()]).map_err(|e|e.to_string())?;
        transaction.execute("INSERT INTO knowledge_chunks_fts (chunk_id,knowledge_base_id,generation_id,document_id,content) VALUES (?1,?2,?3,?4,?5)",params![chunk.id,document.knowledge_base_id,generation_id,document.id,chunk.content]).map_err(|e|e.to_string())?;
        if let (Some(table), Some(items)) = (&vector_table, &vectors) {
            let blob = vector_blob(&items[position]);
            transaction
                .execute(
                    &format!("INSERT INTO {table} (chunk_id,embedding) VALUES (?1,?2)"),
                    params![chunk.id, blob],
                )
                .map_err(|e| e.to_string())?;
        }
    }
    transaction.commit().map_err(|e| e.to_string())?;
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    conn.execute("UPDATE knowledge_documents SET active_version_id=?1,status='indexed',index_error=NULL,updated_at=?2 WHERE id=?3",params![version_id,now(),document.id]).map_err(|e|e.to_string())?;
    job_status(&conn, job_id, "completed", 100, None)?;
    Ok(())
}

fn is_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "bmp"
    )
}

fn ensure_generation(
    conn: &mut Connection,
    kb_id: &str,
    model_id: &str,
    dimensions: i64,
) -> Result<(String, String), String> {
    let existing:Option<(String,String)>=conn.query_row("SELECT id,vector_table_name FROM knowledge_index_generations WHERE knowledge_base_id=?1 AND embedding_model_id=?2 AND dimensions=?3 AND is_active=1 AND archived_at IS NULL",params![kb_id,model_id,dimensions],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
    if let Some(value) = existing {
        return Ok(value);
    }
    let id = new_id();
    let table = format!("knowledge_vectors_{}", id.replace('-', "_"));
    let timestamp = now();
    let transaction = conn.transaction().map_err(|e| e.to_string())?;
    transaction.execute("UPDATE knowledge_index_generations SET is_active=0,archived_at=?1,updated_at=?1 WHERE knowledge_base_id=?2 AND is_active=1",params![timestamp,kb_id]).map_err(|e|e.to_string())?;
    transaction.execute("INSERT INTO knowledge_index_generations (id,knowledge_base_id,embedding_model_id,dimensions,vector_table_name,status,is_active,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,'active',1,?6,?6)",params![id,kb_id,model_id,dimensions,table,timestamp]).map_err(|e|e.to_string())?;
    transaction
        .execute(
            "UPDATE knowledge_bases SET active_generation_id=?1,updated_at=?2 WHERE id=?3",
            params![id, timestamp, kb_id],
        )
        .map_err(|e| e.to_string())?;
    transaction.commit().map_err(|e| e.to_string())?;
    Ok((id, table))
}

fn chunk_manifest(
    manifest: &ExtractManifest,
    target_tokens: usize,
    overlap_tokens: usize,
) -> Vec<Chunk> {
    let target_chars = target_tokens.max(32) * 4;
    let overlap_chars = overlap_tokens.min(target_tokens / 2) * 4;
    let mut chunks = Vec::new();
    let mut index = 0i64;
    for page in &manifest.pages {
        let text = page.text.trim();
        if text.is_empty() {
            continue;
        }
        let chars = text.chars().collect::<Vec<_>>();
        let mut start = 0;
        while start < chars.len() {
            let end = (start + target_chars).min(chars.len());
            let content = chars[start..end]
                .iter()
                .collect::<String>()
                .trim()
                .to_string();
            if !content.is_empty() {
                chunks.push(Chunk {
                    id: new_id(),
                    index,
                    content,
                    heading: page.heading.clone().unwrap_or_default(),
                    page_number: page.page_number,
                    slide_number: page.slide_number,
                    source: page.source.clone(),
                    token_count: ((end - start) + 3) as i64 / 4,
                });
                index += 1;
            }
            if end == chars.len() {
                break;
            }
            start = end.saturating_sub(overlap_chars);
        }
    }
    chunks
}

pub(crate) fn vector_blob(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
fn fail_job(state: &AppState, job_id: &str, document_id: &str, error: &str) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    job_status(&conn, job_id, "failed", 100, Some(error))?;
    conn.execute(
        "UPDATE knowledge_documents SET status='failed',index_error=?1,updated_at=?2 WHERE id=?3",
        params![error, now(), document_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sqlite_vec_is_registered() {
        crate::app::register_sqlite_vec();
        let conn = Connection::open_in_memory().unwrap();
        let version: String = conn
            .query_row("SELECT vec_version()", [], |r| r.get(0))
            .unwrap();
        assert!(version.starts_with('v'));
    }
    #[test]
    fn sqlite_vec_returns_nearest_chunk() {
        crate::app::register_sqlite_vec();
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE VIRTUAL TABLE vectors USING vec0(chunk_id TEXT PRIMARY KEY,embedding float[2]);").unwrap();
        conn.execute(
            "INSERT INTO vectors (chunk_id,embedding) VALUES (?1,?2)",
            params!["near", vector_blob(&[1.0, 0.0])],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO vectors (chunk_id,embedding) VALUES (?1,?2)",
            params!["far", vector_blob(&[0.0, 1.0])],
        )
        .unwrap();
        let id: String = conn
            .query_row(
                "SELECT chunk_id FROM vectors WHERE embedding MATCH ?1 AND k=1 ORDER BY distance",
                params![vector_blob(&[0.9, 0.1])],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(id, "near");
    }
    #[test]
    fn chunks_do_not_cross_pages() {
        let manifest = ExtractManifest {
            parser_name: "test".into(),
            page_count: 2,
            pages: vec![
                super::super::sidecar::ExtractPage {
                    text: "a".repeat(200),
                    page_number: Some(1),
                    slide_number: None,
                    heading: None,
                    source: "text".into(),
                    regions: serde_json::json!({}),
                },
                super::super::sidecar::ExtractPage {
                    text: "b".repeat(200),
                    page_number: Some(2),
                    slide_number: None,
                    heading: None,
                    source: "text".into(),
                    regions: serde_json::json!({}),
                },
            ],
        };
        let chunks = chunk_manifest(&manifest, 32, 8);
        assert!(chunks.iter().all(|chunk| !chunk.content.contains("ab")));
    }

    #[test]
    fn interrupted_jobs_are_requeued_on_startup() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE knowledge_index_jobs(
                id TEXT PRIMARY KEY,status TEXT NOT NULL,progress INTEGER NOT NULL,
                error_message TEXT,cancel_requested INTEGER NOT NULL,started_at TEXT,
                finished_at TEXT,updated_at TEXT NOT NULL
             );
             INSERT INTO knowledge_index_jobs VALUES ('resume','processing',45,NULL,0,'old',NULL,'old');
             INSERT INTO knowledge_index_jobs VALUES ('cancel','processing',45,NULL,1,'old',NULL,'old');",
        )
        .unwrap();
        assert_eq!(recover_interrupted_jobs(&conn).unwrap(), 2);
        let resumed: String = conn
            .query_row(
                "SELECT status FROM knowledge_index_jobs WHERE id='resume'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let cancelled: String = conn
            .query_row(
                "SELECT status FROM knowledge_index_jobs WHERE id='cancel'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(resumed, "pending");
        assert_eq!(cancelled, "cancelled");
    }
}
