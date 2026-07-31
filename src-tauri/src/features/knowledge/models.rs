use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeBase {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) embedding_model_id: Option<String>,
    pub(crate) rerank_model_id: Option<String>,
    pub(crate) chunk_size: i64,
    pub(crate) chunk_overlap: i64,
    pub(crate) retrieval_top_k: i64,
    pub(crate) remote_processing_accepted: bool,
    pub(crate) active_generation_id: Option<String>,
    pub(crate) document_count: i64,
    pub(crate) pending_job_count: i64,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeBaseInput {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) embedding_model_id: Option<String>,
    pub(crate) rerank_model_id: Option<String>,
    pub(crate) chunk_size: Option<i64>,
    pub(crate) chunk_overlap: Option<i64>,
    pub(crate) retrieval_top_k: Option<i64>,
    pub(crate) remote_processing_accepted: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeSource {
    pub(crate) id: String,
    pub(crate) knowledge_base_id: String,
    pub(crate) source_kind: String,
    pub(crate) source_path: String,
    pub(crate) managed_path: Option<String>,
    pub(crate) recursive: bool,
    pub(crate) watch_enabled: bool,
    pub(crate) status: String,
    pub(crate) last_scanned_at: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeDocument {
    pub(crate) id: String,
    pub(crate) knowledge_base_id: String,
    pub(crate) source_root_id: String,
    pub(crate) display_name: String,
    pub(crate) source_path: String,
    pub(crate) mime_type: String,
    pub(crate) size_bytes: i64,
    pub(crate) modified_at: String,
    pub(crate) content_hash: String,
    pub(crate) status: String,
    pub(crate) index_error: Option<String>,
    pub(crate) active_version_id: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeJob {
    pub(crate) id: String,
    pub(crate) knowledge_base_id: String,
    pub(crate) document_id: String,
    pub(crate) document_name: String,
    pub(crate) job_type: String,
    pub(crate) status: String,
    pub(crate) progress: i64,
    pub(crate) attempts: i64,
    pub(crate) error_message: Option<String>,
    pub(crate) cancel_requested: bool,
    pub(crate) created_at: String,
    pub(crate) started_at: Option<String>,
    pub(crate) finished_at: Option<String>,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchHit {
    pub(crate) chunk_id: String,
    pub(crate) document_id: String,
    pub(crate) document_version_id: String,
    pub(crate) document_name: String,
    pub(crate) content: String,
    pub(crate) heading_path: String,
    pub(crate) page_number: Option<i64>,
    pub(crate) slide_number: Option<i64>,
    pub(crate) score: f64,
    pub(crate) rerank_score: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeSearchInput {
    pub(crate) knowledge_base_id: String,
    pub(crate) query: String,
    pub(crate) document_ids: Option<Vec<String>>,
    pub(crate) limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KnowledgeChatInput {
    pub(crate) knowledge_base_id: String,
    pub(crate) content: String,
    pub(crate) conversation_id: Option<String>,
    pub(crate) document_ids: Option<Vec<String>>,
    pub(crate) chat_model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Citation {
    pub(crate) id: String,
    pub(crate) message_id: String,
    pub(crate) citation_index: i64,
    pub(crate) document_id: String,
    pub(crate) document_version_id: String,
    pub(crate) document_name: String,
    pub(crate) chunk_id: String,
    pub(crate) source_label: String,
    pub(crate) page_number: Option<i64>,
    pub(crate) slide_number: Option<i64>,
    pub(crate) quote: String,
    pub(crate) score: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum KnowledgeChatEvent {
    Started {
        conversation_id: String,
        message_id: String,
    },
    Token {
        content: String,
    },
    Citations {
        items: Vec<Citation>,
    },
    Finished {
        conversation_id: String,
        message_id: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct IndexDocument {
    pub(crate) id: String,
    pub(crate) knowledge_base_id: String,
    pub(crate) source_path: String,
    pub(crate) content_hash: String,
}

#[derive(Debug, Clone)]
pub(crate) struct IndexSettings {
    pub(crate) chunk_size: usize,
    pub(crate) chunk_overlap: usize,
    pub(crate) embedding_model_id: Option<String>,
}
