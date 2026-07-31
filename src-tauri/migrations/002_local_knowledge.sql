CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_providers (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  provider_kind TEXT NOT NULL,
  base_url TEXT NOT NULL,
  chat_path TEXT NOT NULL DEFAULT '/v1/chat/completions',
  embedding_path TEXT NOT NULL DEFAULT '/v1/embeddings',
  rerank_path TEXT NOT NULL DEFAULT '/v1/rerank',
  models_path TEXT NOT NULL DEFAULT '/v1/models',
  custom_headers TEXT NOT NULL DEFAULT '{}',
  credential_ref TEXT,
  key_prefix TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_provider_models (
  id TEXT PRIMARY KEY,
  provider_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  display_name TEXT NOT NULL,
  model_role TEXT NOT NULL,
  dimensions INTEGER,
  enabled INTEGER NOT NULL DEFAULT 1,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(provider_id, model_id, model_role)
);

CREATE TABLE IF NOT EXISTS ai_model_defaults (
  model_role TEXT PRIMARY KEY,
  provider_model_id TEXT,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_bases (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  embedding_model_id TEXT,
  rerank_model_id TEXT,
  chunk_size INTEGER NOT NULL DEFAULT 512,
  chunk_overlap INTEGER NOT NULL DEFAULT 96,
  retrieval_top_k INTEGER NOT NULL DEFAULT 8,
  enabled INTEGER NOT NULL DEFAULT 1,
  remote_processing_accepted INTEGER NOT NULL DEFAULT 0,
  active_generation_id TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_source_roots (
  id TEXT PRIMARY KEY,
  knowledge_base_id TEXT NOT NULL,
  source_kind TEXT NOT NULL,
  source_path TEXT NOT NULL,
  managed_path TEXT,
  recursive INTEGER NOT NULL DEFAULT 1,
  watch_enabled INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'ready',
  last_scanned_at TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_documents (
  id TEXT PRIMARY KEY,
  knowledge_base_id TEXT NOT NULL,
  source_root_id TEXT NOT NULL,
  display_name TEXT NOT NULL,
  source_path TEXT NOT NULL,
  mime_type TEXT NOT NULL,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  modified_at TEXT NOT NULL DEFAULT '',
  content_hash TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending',
  index_error TEXT,
  active_version_id TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(knowledge_base_id, source_path)
);

CREATE TABLE IF NOT EXISTS knowledge_document_versions (
  id TEXT PRIMARY KEY,
  document_id TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  parser_name TEXT NOT NULL DEFAULT '',
  manifest_path TEXT NOT NULL DEFAULT '',
  page_count INTEGER NOT NULL DEFAULT 0,
  vision_model_id TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_index_jobs (
  id TEXT PRIMARY KEY,
  knowledge_base_id TEXT NOT NULL,
  document_id TEXT NOT NULL,
  job_type TEXT NOT NULL DEFAULT 'index',
  status TEXT NOT NULL DEFAULT 'pending',
  progress INTEGER NOT NULL DEFAULT 0,
  attempts INTEGER NOT NULL DEFAULT 0,
  error_message TEXT,
  cancel_requested INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  started_at TEXT,
  finished_at TEXT,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_index_generations (
  id TEXT PRIMARY KEY,
  knowledge_base_id TEXT NOT NULL,
  embedding_model_id TEXT NOT NULL,
  dimensions INTEGER NOT NULL,
  vector_table_name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'building',
  is_active INTEGER NOT NULL DEFAULT 0,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_retrieval_hits (
  id TEXT PRIMARY KEY,
  conversation_id TEXT,
  message_id TEXT,
  knowledge_base_id TEXT NOT NULL,
  document_id TEXT NOT NULL,
  chunk_id TEXT NOT NULL,
  retrieval_kind TEXT NOT NULL,
  score REAL NOT NULL,
  rerank_score REAL,
  preview TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_message_citations (
  id TEXT PRIMARY KEY,
  message_id TEXT NOT NULL,
  knowledge_base_id TEXT NOT NULL,
  document_id TEXT NOT NULL,
  document_version_id TEXT NOT NULL,
  chunk_id TEXT NOT NULL,
  citation_index INTEGER NOT NULL,
  source_label TEXT NOT NULL,
  page_number INTEGER,
  slide_number INTEGER,
  quote TEXT NOT NULL,
  score REAL NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_provider_models_role ON ai_provider_models(model_role, enabled, archived_at);
CREATE INDEX IF NOT EXISTS idx_knowledge_documents_kb ON knowledge_documents(knowledge_base_id, status, archived_at);
CREATE INDEX IF NOT EXISTS idx_knowledge_jobs_status ON knowledge_index_jobs(status, created_at);
CREATE INDEX IF NOT EXISTS idx_knowledge_citations_message ON ai_message_citations(message_id, citation_index);

INSERT OR IGNORE INTO ai_model_defaults (model_role, provider_model_id, updated_at)
VALUES ('chat', NULL, datetime('now')), ('vision', NULL, datetime('now')),
       ('embedding', NULL, datetime('now')), ('rerank', NULL, datetime('now'));
