use rusqlite::{params, Connection, OptionalExtension};
use tauri::ipc::Channel;
use tauri::State;

use crate::features::providers;
use crate::state::AppState;
use crate::utils::{new_id, now};

use super::models::{
    Citation, KnowledgeBase, KnowledgeBaseInput, KnowledgeChatEvent, KnowledgeChatInput,
    KnowledgeDocument, KnowledgeJob, KnowledgeSearchInput, KnowledgeSource, SearchHit,
};
use super::{repository, retrieval, sources};

#[tauri::command]
pub(crate) fn knowledge_base_list(state: State<AppState>) -> Result<Vec<KnowledgeBase>, String> {
    repository::list_bases(&Connection::open(&state.db_path).map_err(|e| e.to_string())?)
}
#[tauri::command]
pub(crate) fn knowledge_base_create(
    state: State<AppState>,
    input: KnowledgeBaseInput,
) -> Result<KnowledgeBase, String> {
    repository::save_base(
        &Connection::open(&state.db_path).map_err(|e| e.to_string())?,
        input,
    )
}
#[tauri::command]
pub(crate) fn knowledge_base_update(
    state: State<AppState>,
    input: KnowledgeBaseInput,
) -> Result<KnowledgeBase, String> {
    if input.id.is_none() {
        return Err("知识库 id 不能为空".into());
    }
    repository::save_base(
        &Connection::open(&state.db_path).map_err(|e| e.to_string())?,
        input,
    )
}
#[tauri::command]
pub(crate) fn knowledge_base_archive(state: State<AppState>, id: String) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    let timestamp = now();
    conn.execute(
        "UPDATE knowledge_bases SET archived_at=?1,enabled=0,updated_at=?1 WHERE id=?2",
        params![timestamp, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) fn knowledge_source_list(
    state: State<AppState>,
    knowledge_base_id: String,
) -> Result<Vec<KnowledgeSource>, String> {
    repository::list_sources(
        &Connection::open(&state.db_path).map_err(|e| e.to_string())?,
        &knowledge_base_id,
    )
}
#[tauri::command]
pub(crate) fn knowledge_document_list(
    state: State<AppState>,
    knowledge_base_id: String,
    offset: Option<i64>,
    limit: Option<i64>,
) -> Result<Vec<KnowledgeDocument>, String> {
    repository::list_documents(
        &Connection::open(&state.db_path).map_err(|e| e.to_string())?,
        &knowledge_base_id,
        offset.unwrap_or(0),
        limit.unwrap_or(200),
    )
}
#[tauri::command]
pub(crate) fn knowledge_jobs(
    state: State<AppState>,
    knowledge_base_id: String,
    limit: Option<i64>,
) -> Result<Vec<KnowledgeJob>, String> {
    repository::list_jobs(
        &Connection::open(&state.db_path).map_err(|e| e.to_string())?,
        &knowledge_base_id,
        limit.unwrap_or(100),
    )
}

#[tauri::command]
pub(crate) fn knowledge_add_files(
    state: State<AppState>,
    knowledge_base_id: String,
    paths: Vec<String>,
) -> Result<usize, String> {
    sources::add_files(&state, &knowledge_base_id, paths)
}
#[tauri::command]
pub(crate) fn knowledge_add_directory(
    state: State<AppState>,
    knowledge_base_id: String,
    path: String,
) -> Result<usize, String> {
    sources::add_directory(&state, &knowledge_base_id, path)
}
#[tauri::command]
pub(crate) fn knowledge_rescan(
    state: State<AppState>,
    knowledge_base_id: String,
) -> Result<usize, String> {
    sources::rescan_all(&state, &knowledge_base_id)
}
#[tauri::command]
pub(crate) fn knowledge_archive_source(state: State<AppState>, id: String) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    let timestamp = now();
    conn.execute("UPDATE knowledge_source_roots SET archived_at=?1,watch_enabled=0,status='archived',updated_at=?1 WHERE id=?2",params![timestamp,id]).map_err(|e|e.to_string())?;
    conn.execute("UPDATE knowledge_documents SET archived_at=?1,status='archived',updated_at=?1 WHERE source_root_id=?2",params![timestamp,id]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) fn knowledge_job_retry(state: State<AppState>, id: String) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    conn.execute("UPDATE knowledge_index_jobs SET status='pending',progress=0,error_message=NULL,cancel_requested=0,started_at=NULL,finished_at=NULL,updated_at=?1 WHERE id=?2 AND status IN ('failed','cancelled')",params![now(),id]).map_err(|e|e.to_string())?;
    Ok(())
}
#[tauri::command]
pub(crate) fn knowledge_job_cancel(state: State<AppState>, id: String) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    conn.execute("UPDATE knowledge_index_jobs SET cancel_requested=1,status=CASE WHEN status='pending' THEN 'cancelled' ELSE status END,updated_at=?1 WHERE id=?2 AND status IN ('pending','processing')",params![now(),id]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn knowledge_search(
    state: State<'_, AppState>,
    input: KnowledgeSearchInput,
) -> Result<Vec<SearchHit>, String> {
    retrieval::search(&state, &input).await
}

#[tauri::command]
pub(crate) async fn knowledge_chat_send(
    state: State<'_, AppState>,
    input: KnowledgeChatInput,
    on_event: Channel<KnowledgeChatEvent>,
) -> Result<(), String> {
    if input.content.trim().is_empty() {
        return Err("问题不能为空".into());
    }
    let conversation_id = input.conversation_id.clone().unwrap_or_else(new_id);
    let user_message_id = new_id();
    let assistant_message_id = new_id();
    let result = knowledge_chat_inner(
        &state,
        &input,
        &conversation_id,
        &user_message_id,
        &assistant_message_id,
        &on_event,
    )
    .await;
    if let Err(error) = &result {
        let _ = on_event.send(KnowledgeChatEvent::Error {
            message: error.clone(),
        });
    }
    result
}

async fn knowledge_chat_inner(
    state: &AppState,
    input: &KnowledgeChatInput,
    conversation_id: &str,
    user_message_id: &str,
    assistant_message_id: &str,
    on_event: &Channel<KnowledgeChatEvent>,
) -> Result<(), String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    let timestamp = now();
    conn.execute("INSERT INTO ai_conversations (id,title,mode,knowledge_base_id,document_scope,chat_model_id,created_at,updated_at) VALUES (?1,?2,'knowledge',?3,?4,?5,?6,?6) ON CONFLICT(id) DO UPDATE SET knowledge_base_id=excluded.knowledge_base_id,document_scope=excluded.document_scope,chat_model_id=excluded.chat_model_id,updated_at=excluded.updated_at",params![conversation_id,input.content.chars().take(24).collect::<String>(),input.knowledge_base_id,serde_json::to_string(&input.document_ids.clone().unwrap_or_default()).map_err(|e|e.to_string())?,input.chat_model_id,timestamp]).map_err(|e|e.to_string())?;
    conn.execute("INSERT INTO ai_messages (id,conversation_id,role,content,created_at) VALUES (?1,?2,'user',?3,?4)",params![user_message_id,conversation_id,input.content,now()]).map_err(|e|e.to_string())?;
    on_event
        .send(KnowledgeChatEvent::Started {
            conversation_id: conversation_id.into(),
            message_id: assistant_message_id.into(),
        })
        .map_err(|e| e.to_string())?;
    drop(conn);
    let hits = retrieval::search(
        state,
        &KnowledgeSearchInput {
            knowledge_base_id: input.knowledge_base_id.clone(),
            query: input.content.clone(),
            document_ids: input.document_ids.clone(),
            limit: Some(8),
        },
    )
    .await?;
    let (answer, cited) = if hits.is_empty() {
        (
            "现有知识库中没有足够证据回答这个问题。".to_string(),
            Vec::new(),
        )
    } else {
        let context = hits
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                format!(
                    "[{}] 文件：{}{}\n{}",
                    index + 1,
                    hit.document_name,
                    location_label(hit),
                    hit.content
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
        let chat_model = input
            .chat_model_id
            .clone()
            .or(conn
                .query_row(
                    "SELECT provider_model_id FROM ai_model_defaults WHERE model_role='chat'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .flatten())
            .ok_or_else(|| "请先在设置中选择默认对话模型".to_string())?;
        drop(conn);
        let raw=providers::chat_completion(&state.db_path,&chat_model,vec![serde_json::json!({"role":"system","content":"你是 FastNote 本地知识库助手。只能根据给定来源回答，每个事实必须引用 [编号]。禁止编造来源编号；证据不足时明确回答无法从现有知识库确认。"}),serde_json::json!({"role":"user","content":format!("来源：\n{context}\n\n问题：{}",input.content)})]).await?;
        sanitize_citations(&raw, hits.len())
    };
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO ai_messages (id,conversation_id,role,content,created_at) VALUES (?1,?2,'assistant',?3,?4)",params![assistant_message_id,conversation_id,answer,now()]).map_err(|e|e.to_string())?;
    let citations = save_citations(
        &conn,
        &input.knowledge_base_id,
        assistant_message_id,
        &hits,
        &cited,
    )?;
    for part in split_stream(&answer, 24) {
        on_event
            .send(KnowledgeChatEvent::Token { content: part })
            .map_err(|e| e.to_string())?;
    }
    on_event
        .send(KnowledgeChatEvent::Citations { items: citations })
        .map_err(|e| e.to_string())?;
    on_event
        .send(KnowledgeChatEvent::Finished {
            conversation_id: conversation_id.into(),
            message_id: assistant_message_id.into(),
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn save_citations(
    conn: &Connection,
    kb_id: &str,
    message_id: &str,
    hits: &[SearchHit],
    cited: &[usize],
) -> Result<Vec<Citation>, String> {
    let mut values = Vec::new();
    for index in cited {
        let Some(hit) = hits.get(index - 1) else {
            continue;
        };
        let citation = Citation {
            id: new_id(),
            message_id: message_id.into(),
            citation_index: *index as i64,
            document_id: hit.document_id.clone(),
            document_version_id: hit.document_version_id.clone(),
            document_name: hit.document_name.clone(),
            chunk_id: hit.chunk_id.clone(),
            source_label: format!("[{}]", index),
            page_number: hit.page_number,
            slide_number: hit.slide_number,
            quote: hit.content.clone(),
            score: hit.rerank_score.unwrap_or(hit.score),
        };
        conn.execute("INSERT INTO ai_message_citations (id,message_id,knowledge_base_id,document_id,document_version_id,chunk_id,citation_index,source_label,page_number,slide_number,quote,score,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",params![citation.id,citation.message_id,kb_id,citation.document_id,citation.document_version_id,citation.chunk_id,citation.citation_index,citation.source_label,citation.page_number,citation.slide_number,citation.quote,citation.score,now()]).map_err(|e|e.to_string())?;
        values.push(citation);
    }
    Ok(values)
}
fn location_label(hit: &SearchHit) -> String {
    if let Some(page) = hit.page_number {
        format!("，第 {page} 页")
    } else if let Some(slide) = hit.slide_number {
        format!("，第 {slide} 张幻灯片")
    } else {
        String::new()
    }
}
fn sanitize_citations(value: &str, max: usize) -> (String, Vec<usize>) {
    let chars = value.chars().collect::<Vec<_>>();
    let mut output = String::new();
    let mut cited = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            let mut j = i + 1;
            let mut digits = String::new();
            while j < chars.len() && chars[j].is_ascii_digit() {
                digits.push(chars[j]);
                j += 1;
            }
            if j < chars.len() && chars[j] == ']' && !digits.is_empty() {
                if let Ok(index) = digits.parse::<usize>() {
                    if index >= 1 && index <= max {
                        output.extend(chars[i..=j].iter());
                        if !cited.contains(&index) {
                            cited.push(index);
                        }
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        output.push(chars[i]);
        i += 1;
    }
    cited.sort_unstable();
    (output, cited)
}
fn split_stream(value: &str, size: usize) -> Vec<String> {
    let chars = value.chars().collect::<Vec<_>>();
    chars
        .chunks(size)
        .map(|part| part.iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::sanitize_citations;
    #[test]
    fn invalid_citations_are_removed() {
        let (answer, items) = sanitize_citations("事实[1]与虚构[9]", 2);
        assert_eq!(answer, "事实[1]与虚构");
        assert_eq!(items, vec![1]);
    }
}
