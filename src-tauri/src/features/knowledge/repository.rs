use rusqlite::{params, Connection, OptionalExtension};

use crate::utils::{new_id, now};

use super::models::{
    IndexDocument, IndexSettings, KnowledgeBase, KnowledgeBaseInput, KnowledgeDocument,
    KnowledgeJob, KnowledgeSource,
};

pub(crate) fn list_bases(conn: &Connection) -> Result<Vec<KnowledgeBase>, String> {
    let mut stmt = conn.prepare(
        "SELECT kb.id,kb.name,kb.description,kb.embedding_model_id,kb.rerank_model_id,kb.chunk_size,kb.chunk_overlap,
         kb.retrieval_top_k,kb.remote_processing_accepted,kb.active_generation_id,kb.created_at,kb.updated_at,
         (SELECT COUNT(*) FROM knowledge_documents d WHERE d.knowledge_base_id=kb.id AND d.archived_at IS NULL),
         (SELECT COUNT(*) FROM knowledge_index_jobs j WHERE j.knowledge_base_id=kb.id AND j.status IN ('pending','processing'))
         FROM knowledge_bases kb WHERE kb.archived_at IS NULL ORDER BY kb.updated_at DESC"
    ).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], map_base)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(crate) fn read_base(conn: &Connection, id: &str) -> Result<KnowledgeBase, String> {
    conn.query_row(
        "SELECT kb.id,kb.name,kb.description,kb.embedding_model_id,kb.rerank_model_id,kb.chunk_size,kb.chunk_overlap,
         kb.retrieval_top_k,kb.remote_processing_accepted,kb.active_generation_id,kb.created_at,kb.updated_at,
         (SELECT COUNT(*) FROM knowledge_documents d WHERE d.knowledge_base_id=kb.id AND d.archived_at IS NULL),
         (SELECT COUNT(*) FROM knowledge_index_jobs j WHERE j.knowledge_base_id=kb.id AND j.status IN ('pending','processing'))
         FROM knowledge_bases kb WHERE kb.id=?1 AND kb.archived_at IS NULL",
        params![id], map_base
    ).map_err(|error| error.to_string())
}

fn map_base(row: &rusqlite::Row) -> rusqlite::Result<KnowledgeBase> {
    Ok(KnowledgeBase {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        embedding_model_id: row.get(3)?,
        rerank_model_id: row.get(4)?,
        chunk_size: row.get(5)?,
        chunk_overlap: row.get(6)?,
        retrieval_top_k: row.get(7)?,
        remote_processing_accepted: row.get::<_, i64>(8)? == 1,
        active_generation_id: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        document_count: row.get(12)?,
        pending_job_count: row.get(13)?,
    })
}

pub(crate) fn save_base(
    conn: &Connection,
    input: KnowledgeBaseInput,
) -> Result<KnowledgeBase, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("知识库名称不能为空".into());
    }
    let chunk_size = input.chunk_size.unwrap_or(512).clamp(128, 2048);
    let overlap = input.chunk_overlap.unwrap_or(96).clamp(0, chunk_size / 2);
    let id = input.id.unwrap_or_else(new_id);
    let timestamp = now();
    conn.execute(
        "INSERT INTO knowledge_bases (id,name,description,embedding_model_id,rerank_model_id,chunk_size,chunk_overlap,retrieval_top_k,remote_processing_accepted,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name,description=excluded.description,embedding_model_id=excluded.embedding_model_id,
         rerank_model_id=excluded.rerank_model_id,chunk_size=excluded.chunk_size,chunk_overlap=excluded.chunk_overlap,
         retrieval_top_k=excluded.retrieval_top_k,remote_processing_accepted=excluded.remote_processing_accepted,updated_at=excluded.updated_at",
        params![id,name,input.description.unwrap_or_default(),input.embedding_model_id,input.rerank_model_id,chunk_size,overlap,
            input.retrieval_top_k.unwrap_or(8).clamp(1,20),input.remote_processing_accepted.unwrap_or(false),timestamp]
    ).map_err(|error| error.to_string())?;
    read_base(conn, &id)
}

pub(crate) fn list_sources(conn: &Connection, kb_id: &str) -> Result<Vec<KnowledgeSource>, String> {
    let mut stmt=conn.prepare("SELECT id,knowledge_base_id,source_kind,source_path,managed_path,recursive,watch_enabled,status,last_scanned_at,created_at,updated_at FROM knowledge_source_roots WHERE knowledge_base_id=?1 AND archived_at IS NULL ORDER BY created_at DESC").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![kb_id], |r| {
            Ok(KnowledgeSource {
                id: r.get(0)?,
                knowledge_base_id: r.get(1)?,
                source_kind: r.get(2)?,
                source_path: r.get(3)?,
                managed_path: r.get(4)?,
                recursive: r.get::<_, i64>(5)? == 1,
                watch_enabled: r.get::<_, i64>(6)? == 1,
                status: r.get(7)?,
                last_scanned_at: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub(crate) fn list_documents(
    conn: &Connection,
    kb_id: &str,
    offset: i64,
    limit: i64,
) -> Result<Vec<KnowledgeDocument>, String> {
    let mut stmt=conn.prepare("SELECT id,knowledge_base_id,source_root_id,display_name,source_path,mime_type,size_bytes,modified_at,content_hash,status,index_error,active_version_id,created_at,updated_at FROM knowledge_documents WHERE knowledge_base_id=?1 AND archived_at IS NULL ORDER BY updated_at DESC LIMIT ?2 OFFSET ?3").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(
            params![kb_id, limit.clamp(1, 500), offset.max(0)],
            map_document,
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

fn map_document(row: &rusqlite::Row) -> rusqlite::Result<KnowledgeDocument> {
    Ok(KnowledgeDocument {
        id: row.get(0)?,
        knowledge_base_id: row.get(1)?,
        source_root_id: row.get(2)?,
        display_name: row.get(3)?,
        source_path: row.get(4)?,
        mime_type: row.get(5)?,
        size_bytes: row.get(6)?,
        modified_at: row.get(7)?,
        content_hash: row.get(8)?,
        status: row.get(9)?,
        index_error: row.get(10)?,
        active_version_id: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
    })
}

pub(crate) fn list_jobs(
    conn: &Connection,
    kb_id: &str,
    limit: i64,
) -> Result<Vec<KnowledgeJob>, String> {
    let mut stmt=conn.prepare("SELECT j.id,j.knowledge_base_id,j.document_id,d.display_name,j.job_type,j.status,j.progress,j.attempts,j.error_message,j.cancel_requested,j.created_at,j.started_at,j.finished_at,j.updated_at FROM knowledge_index_jobs j INNER JOIN knowledge_documents d ON d.id=j.document_id WHERE j.knowledge_base_id=?1 ORDER BY j.created_at DESC LIMIT ?2").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![kb_id, limit.clamp(1, 500)], |r| {
            Ok(KnowledgeJob {
                id: r.get(0)?,
                knowledge_base_id: r.get(1)?,
                document_id: r.get(2)?,
                document_name: r.get(3)?,
                job_type: r.get(4)?,
                status: r.get(5)?,
                progress: r.get(6)?,
                attempts: r.get(7)?,
                error_message: r.get(8)?,
                cancel_requested: r.get::<_, i64>(9)? == 1,
                created_at: r.get(10)?,
                started_at: r.get(11)?,
                finished_at: r.get(12)?,
                updated_at: r.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub(crate) fn claim_next_job(
    conn: &mut Connection,
) -> Result<Option<(String, IndexDocument, IndexSettings)>, String> {
    let transaction = conn.transaction().map_err(|e| e.to_string())?;
    let item=transaction.query_row("SELECT j.id,d.id,d.knowledge_base_id,d.source_path,d.content_hash,k.chunk_size,k.chunk_overlap,
        COALESCE(k.embedding_model_id,(SELECT provider_model_id FROM ai_model_defaults WHERE model_role='embedding'))
        FROM knowledge_index_jobs j INNER JOIN knowledge_documents d ON d.id=j.document_id INNER JOIN knowledge_bases k ON k.id=d.knowledge_base_id
        WHERE j.status='pending' AND j.cancel_requested=0 AND d.archived_at IS NULL AND d.status<>'missing' AND k.archived_at IS NULL ORDER BY j.created_at LIMIT 1",[],|r|Ok((r.get(0)?,IndexDocument{id:r.get(1)?,knowledge_base_id:r.get(2)?,source_path:r.get(3)?,content_hash:r.get(4)?},IndexSettings{chunk_size:r.get::<_,i64>(5)? as usize,chunk_overlap:r.get::<_,i64>(6)? as usize,embedding_model_id:r.get(7)?}))).optional().map_err(|e|e.to_string())
        ?;
    if let Some((job_id, _, _)) = &item {
        transaction.execute("UPDATE knowledge_index_jobs SET status='processing',progress=5,attempts=attempts+1,started_at=COALESCE(started_at,?1),updated_at=?1 WHERE id=?2 AND status='pending'",params![now(),job_id]).map_err(|e|e.to_string())?;
    }
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(item)
}

pub(crate) fn job_status(
    conn: &Connection,
    id: &str,
    status: &str,
    progress: i64,
    error: Option<&str>,
) -> Result<(), String> {
    conn.execute("UPDATE knowledge_index_jobs SET status=?1,progress=?2,error_message=?3,attempts=attempts+CASE WHEN ?1='processing' THEN 1 ELSE 0 END,started_at=CASE WHEN ?1='processing' THEN COALESCE(started_at,?4) ELSE started_at END,finished_at=CASE WHEN ?1 IN ('completed','failed','cancelled') THEN ?4 ELSE finished_at END,updated_at=?4 WHERE id=?5",params![status,progress,error,now(),id]).map_err(|e|e.to_string())?;
    Ok(())
}
