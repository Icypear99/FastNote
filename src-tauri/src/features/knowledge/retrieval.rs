use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};

use crate::features::providers;
use crate::state::AppState;

use super::index::vector_blob;
use super::models::{KnowledgeSearchInput, SearchHit};

pub(crate) async fn search(
    state: &AppState,
    input: &KnowledgeSearchInput,
) -> Result<Vec<SearchHit>, String> {
    let query = input.query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let scope = input
        .document_ids
        .clone()
        .unwrap_or_default()
        .into_iter()
        .collect::<HashSet<_>>();
    let active_documents = active_document_ids(&state.db_path, &input.knowledge_base_id, &scope)?;
    if active_documents.is_empty() {
        return Ok(Vec::new());
    }
    let index_conn = Connection::open(&state.knowledge_index_path).map_err(|e| e.to_string())?;
    let keyword = keyword_hits(
        &index_conn,
        &input.knowledge_base_id,
        query,
        &active_documents,
    )?;
    let (embedding_model, generation, vector_table, rerank_model, accepted) = {
        let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
        conn.query_row("SELECT COALESCE(k.embedding_model_id,(SELECT provider_model_id FROM ai_model_defaults WHERE model_role='embedding')),k.active_generation_id,g.vector_table_name,COALESCE(k.rerank_model_id,(SELECT provider_model_id FROM ai_model_defaults WHERE model_role='rerank')),k.remote_processing_accepted FROM knowledge_bases k LEFT JOIN knowledge_index_generations g ON g.id=k.active_generation_id WHERE k.id=?1 AND k.archived_at IS NULL",params![input.knowledge_base_id],|r|Ok((r.get::<_,Option<String>>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,i64>(4)?==1))).map_err(|e|e.to_string())?
    };
    let semantic = if let (Some(model), Some(generation), Some(table)) =
        (embedding_model, generation, vector_table)
    {
        if !accepted {
            return Err("首次使用远程 Embedding 前，请先确认文档片段会发送给服务商".into());
        }
        validate_table_name(&table)?;
        let vector = providers::embed_texts(&state.db_path, &model, &[query.to_string()])
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| "查询向量为空".to_string())?;
        vector_hits(
            &index_conn,
            &input.knowledge_base_id,
            &generation,
            &table,
            &vector,
            &active_documents,
        )?
    } else {
        Vec::new()
    };
    let mut merged = rrf_merge(&keyword, &semantic, 60.0);
    merged.truncate(30);
    let mut hits = merged
        .into_iter()
        .map(|(chunk_id, score)| load_hit(&index_conn, &state.db_path, &chunk_id, score))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(model) = rerank_model {
        if accepted && !hits.is_empty() {
            let docs = hits
                .iter()
                .map(|hit| hit.content.clone())
                .collect::<Vec<_>>();
            let ranks = providers::rerank_documents(&state.db_path, &model, query, &docs).await?;
            for (index, score) in ranks {
                if let Some(hit) = hits.get_mut(index) {
                    hit.rerank_score = Some(score);
                }
            }
            hits.sort_by(|a, b| {
                b.rerank_score
                    .unwrap_or(f64::NEG_INFINITY)
                    .total_cmp(&a.rerank_score.unwrap_or(f64::NEG_INFINITY))
            });
        }
    }
    hits.truncate(input.limit.unwrap_or(8).clamp(1, 20));
    Ok(hits)
}

fn active_document_ids(
    db_path: &std::path::Path,
    kb_id: &str,
    scope: &HashSet<String>,
) -> Result<HashSet<String>, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id FROM knowledge_documents
             WHERE knowledge_base_id=?1 AND status='indexed' AND archived_at IS NULL",
        )
        .map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map(params![kb_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(filter_active_document_ids(ids, scope))
}

fn filter_active_document_ids(ids: Vec<String>, scope: &HashSet<String>) -> HashSet<String> {
    ids.into_iter()
        .filter(|id| scope.is_empty() || scope.contains(id))
        .collect()
}

fn keyword_hits(
    conn: &Connection,
    kb_id: &str,
    query: &str,
    active_documents: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let sql = if query.chars().count() >= 3 {
        "SELECT c.id,c.document_id FROM knowledge_chunks_fts f INNER JOIN knowledge_chunks c ON c.id=f.chunk_id WHERE knowledge_chunks_fts MATCH ?1 AND c.knowledge_base_id=?2 AND c.is_active=1 ORDER BY bm25(knowledge_chunks_fts) LIMIT 80"
    } else {
        "SELECT id,document_id FROM knowledge_chunks WHERE content LIKE ?1 AND knowledge_base_id=?2 AND is_active=1 ORDER BY created_at DESC LIMIT 80"
    };
    let needle = if query.chars().count() >= 3 {
        query.to_string()
    } else {
        format!("%{query}%")
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![needle, kb_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|(_, doc)| active_documents.contains(doc))
        .take(40)
        .map(|(id, _)| id)
        .collect())
}

fn vector_hits(
    conn: &Connection,
    kb_id: &str,
    generation: &str,
    table: &str,
    vector: &[f32],
    active_documents: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let sql=format!("SELECT v.chunk_id,c.document_id FROM {table} v INNER JOIN knowledge_chunks c ON c.id=v.chunk_id WHERE v.embedding MATCH ?1 AND k=80 AND c.knowledge_base_id=?2 AND c.generation_id=?3 AND c.is_active=1 ORDER BY v.distance");
    let blob = vector_blob(vector);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![blob, kb_id, generation], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|(_, doc)| active_documents.contains(doc))
        .take(40)
        .map(|(id, _)| id)
        .collect())
}

fn load_hit(
    index_conn: &Connection,
    db_path: &std::path::Path,
    chunk_id: &str,
    score: f64,
) -> Result<SearchHit, String> {
    let (document_id,version,content,heading,page,slide)=index_conn.query_row("SELECT document_id,document_version_id,content,heading_path,page_number,slide_number FROM knowledge_chunks WHERE id=?1 AND is_active=1",params![chunk_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<i64>>(4)?,r.get::<_,Option<i64>>(5)?))).map_err(|e|e.to_string())?;
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    let name = conn
        .query_row(
            "SELECT display_name FROM knowledge_documents WHERE id=?1",
            params![document_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(SearchHit {
        chunk_id: chunk_id.into(),
        document_id,
        document_version_id: version,
        document_name: name,
        content,
        heading_path: heading,
        page_number: page,
        slide_number: slide,
        score,
        rerank_score: None,
    })
}

fn validate_table_name(value: &str) -> Result<(), String> {
    if value.starts_with("knowledge_vectors_")
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        Ok(())
    } else {
        Err("向量表名称无效".into())
    }
}

pub(crate) fn rrf_merge(keyword: &[String], semantic: &[String], k: f64) -> Vec<(String, f64)> {
    let mut scores = HashMap::<String, f64>::new();
    for list in [keyword, semantic] {
        for (rank, id) in list.iter().enumerate() {
            *scores.entry(id.clone()).or_default() += 1.0 / (k + rank as f64 + 1.0);
        }
    }
    let mut values = scores.into_iter().collect::<Vec<_>>();
    values.sort_by(|a, b| b.1.total_cmp(&a.1));
    values
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{filter_active_document_ids, rrf_merge};
    #[test]
    fn rrf_rewards_results_present_in_both_lists() {
        let result = rrf_merge(&["a".into(), "b".into()], &["b".into(), "c".into()], 60.0);
        assert_eq!(result[0].0, "b");
    }

    #[test]
    fn document_scope_only_keeps_active_selected_documents() {
        let scope = HashSet::from(["active".to_string(), "missing".to_string()]);
        let result =
            filter_active_document_ids(vec!["active".into(), "other-active".into()], &scope);
        assert_eq!(result, HashSet::from(["active".to_string()]));
    }
}
