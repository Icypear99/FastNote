use base64::Engine;
use keyring::Entry;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;
use tauri::State;

use crate::models::{AiProvider, ModelDefaults, ProviderInput, ProviderModel, ProviderModelInput};
use crate::state::{open_db, AppState};
use crate::utils::{new_id, now};

const KEYRING_SERVICE: &str = "FastNote";
const PROVIDER_KINDS: [&str; 6] = [
    "openai",
    "deepseek",
    "glm",
    "siliconflow",
    "minimax",
    "custom",
];
const MODEL_ROLES: [&str; 4] = ["chat", "vision", "embedding", "rerank"];

#[tauri::command]
pub(crate) fn provider_list(state: State<AppState>) -> Result<Vec<AiProvider>, String> {
    read_providers(&open_db(&state)?)
}

#[tauri::command]
pub(crate) fn provider_create(
    state: State<AppState>,
    input: ProviderInput,
) -> Result<AiProvider, String> {
    validate_provider_input(&input)?;
    let conn = open_db(&state)?;
    let id = input.id.unwrap_or_else(new_id);
    let timestamp = now();
    conn.execute(
        "INSERT INTO ai_providers
         (id, name, provider_kind, base_url, chat_path, embedding_path, rerank_path, models_path,
          custom_headers, enabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            id,
            input.name.trim(),
            input.provider_kind,
            trim_base(&input.base_url),
            input
                .chat_path
                .unwrap_or_else(|| "/v1/chat/completions".into()),
            input
                .embedding_path
                .unwrap_or_else(|| "/v1/embeddings".into()),
            input.rerank_path.unwrap_or_else(|| "/v1/rerank".into()),
            input.models_path.unwrap_or_else(|| "/v1/models".into()),
            validate_headers_json(input.custom_headers.as_deref().unwrap_or("{}"))?,
            input.enabled.unwrap_or(true),
            timestamp
        ],
    )
    .map_err(|error| error.to_string())?;
    read_provider(&conn, &id)
}

#[tauri::command]
pub(crate) fn provider_update(
    state: State<AppState>,
    input: ProviderInput,
) -> Result<AiProvider, String> {
    validate_provider_input(&input)?;
    let id = input
        .id
        .clone()
        .ok_or_else(|| "服务商 id 不能为空".to_string())?;
    let conn = open_db(&state)?;
    conn.execute(
        "UPDATE ai_providers SET name=?1, provider_kind=?2, base_url=?3, chat_path=?4,
         embedding_path=?5, rerank_path=?6, models_path=?7, custom_headers=?8, enabled=?9,
         updated_at=?10 WHERE id=?11 AND archived_at IS NULL",
        params![
            input.name.trim(),
            input.provider_kind,
            trim_base(&input.base_url),
            input
                .chat_path
                .unwrap_or_else(|| "/v1/chat/completions".into()),
            input
                .embedding_path
                .unwrap_or_else(|| "/v1/embeddings".into()),
            input.rerank_path.unwrap_or_else(|| "/v1/rerank".into()),
            input.models_path.unwrap_or_else(|| "/v1/models".into()),
            validate_headers_json(input.custom_headers.as_deref().unwrap_or("{}"))?,
            input.enabled.unwrap_or(true),
            now(),
            id
        ],
    )
    .map_err(|error| error.to_string())?;
    read_provider(&conn, &id)
}

#[tauri::command]
pub(crate) fn provider_archive(state: State<AppState>, id: String) -> Result<(), String> {
    let conn = open_db(&state)?;
    let timestamp = now();
    conn.execute(
        "UPDATE ai_providers SET archived_at=?1, enabled=0, updated_at=?1 WHERE id=?2",
        params![timestamp, id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) fn provider_secret_set(
    state: State<AppState>,
    provider_id: String,
    api_key: String,
) -> Result<AiProvider, String> {
    let conn = open_db(&state)?;
    read_provider(&conn, &provider_id)?;
    let credential_ref = format!("provider:{provider_id}");
    Entry::new(KEYRING_SERVICE, &credential_ref)
        .map_err(|error| error.to_string())?
        .set_password(api_key.trim())
        .map_err(|error| format!("保存系统凭据失败：{error}"))?;
    let prefix: String = api_key.trim().chars().take(6).collect();
    conn.execute(
        "UPDATE ai_providers SET credential_ref=?1, key_prefix=?2, updated_at=?3 WHERE id=?4",
        params![credential_ref, prefix, now(), provider_id],
    )
    .map_err(|error| error.to_string())?;
    read_provider(&conn, &provider_id)
}

#[tauri::command]
pub(crate) async fn provider_test(state: State<'_, AppState>, id: String) -> Result<u128, String> {
    let conn = open_db(&state)?;
    let provider = read_provider(&conn, &id)?;
    let started = std::time::Instant::now();
    let client = provider_client(&conn, &provider)?;
    let response = client
        .get(endpoint(&provider.base_url, &provider.models_path))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("服务商返回 {}", response.status()));
    }
    Ok(started.elapsed().as_millis())
}

#[tauri::command]
pub(crate) async fn provider_sync_models(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ProviderModel>, String> {
    let conn = open_db(&state)?;
    let provider = read_provider(&conn, &id)?;
    let response = provider_client(&conn, &provider)?
        .get(endpoint(&provider.base_url, &provider.models_path))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("同步模型失败：{}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    let models = value
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for item in models {
        let Some(model_id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let role = infer_role(model_id);
        upsert_model(
            &conn,
            ProviderModelInput {
                id: None,
                provider_id: id.clone(),
                model_id: model_id.into(),
                display_name: Some(model_id.into()),
                model_role: role.into(),
                dimensions: None,
                enabled: Some(true),
            },
        )?;
    }
    read_models(&conn, &id)
}

#[tauri::command]
pub(crate) fn model_upsert(
    state: State<AppState>,
    input: ProviderModelInput,
) -> Result<ProviderModel, String> {
    upsert_model(&open_db(&state)?, input)
}

#[tauri::command]
pub(crate) fn model_set_default(
    state: State<AppState>,
    model_role: String,
    provider_model_id: Option<String>,
) -> Result<ModelDefaults, String> {
    if !MODEL_ROLES.contains(&model_role.as_str()) {
        return Err("模型角色无效".into());
    }
    let conn = open_db(&state)?;
    if let Some(id) = &provider_model_id {
        read_model(&conn, id)?;
    }
    conn.execute("INSERT INTO ai_model_defaults (model_role, provider_model_id, updated_at) VALUES (?1, ?2, ?3)
        ON CONFLICT(model_role) DO UPDATE SET provider_model_id=excluded.provider_model_id, updated_at=excluded.updated_at",
        params![model_role, provider_model_id, now()]).map_err(|error| error.to_string())?;
    read_model_defaults(&conn)
}

#[tauri::command]
pub(crate) fn model_defaults(state: State<AppState>) -> Result<ModelDefaults, String> {
    read_model_defaults(&open_db(&state)?)
}

pub(crate) fn read_model_defaults(conn: &Connection) -> Result<ModelDefaults, String> {
    let get = |role: &str| {
        conn.query_row(
            "SELECT provider_model_id FROM ai_model_defaults WHERE model_role=?1",
            params![role],
            |row| row.get(0),
        )
        .optional()
        .map(|value| value.flatten())
        .map_err(|error| error.to_string())
    };
    Ok(ModelDefaults {
        chat: get("chat")?,
        vision: get("vision")?,
        embedding: get("embedding")?,
        rerank: get("rerank")?,
    })
}

pub(crate) fn read_model_with_provider(
    conn: &Connection,
    id: &str,
) -> Result<(ProviderModel, AiProvider), String> {
    let model = read_model(conn, id)?;
    let provider = read_provider(conn, &model.provider_id)?;
    Ok((model, provider))
}

pub(crate) fn api_key(provider: &AiProvider, conn: &Connection) -> Result<String, String> {
    let credential_ref: Option<String> = conn
        .query_row(
            "SELECT credential_ref FROM ai_providers WHERE id=?1",
            params![provider.id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .flatten();
    let credential_ref = credential_ref.ok_or_else(|| "服务商尚未配置 API Key".to_string())?;
    Entry::new(KEYRING_SERVICE, &credential_ref)
        .map_err(|error| error.to_string())?
        .get_password()
        .map_err(|error| format!("读取系统凭据失败：{error}"))
}

pub(crate) fn request_headers(provider: &AiProvider, api_key: &str) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {api_key}")).map_err(|error| error.to_string())?,
    );
    let custom: Value =
        serde_json::from_str(&provider.custom_headers).map_err(|error| error.to_string())?;
    if let Some(map) = custom.as_object() {
        for (key, value) in map {
            let Some(value) = value.as_str() else {
                continue;
            };
            headers.insert(
                HeaderName::from_bytes(key.as_bytes()).map_err(|error| error.to_string())?,
                HeaderValue::from_str(value).map_err(|error| error.to_string())?,
            );
        }
    }
    Ok(headers)
}

pub(crate) fn endpoint(base: &str, path: &str) -> String {
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    format!("{}{path}", trim_base(base))
}

pub(crate) fn provider_client(
    conn: &Connection,
    provider: &AiProvider,
) -> Result<reqwest::Client, String> {
    let key = api_key(provider, conn)?;
    let headers = request_headers(provider, &key)?;
    reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .map_err(|error| error.to_string())
}

pub(crate) async fn embed_texts(
    db_path: &Path,
    provider_model_id: &str,
    texts: &[String],
) -> Result<Vec<Vec<f32>>, String> {
    let (model_id, provider, client) = {
        let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
        let (model, provider) = read_model_with_provider(&conn, provider_model_id)?;
        if model.model_role != "embedding" {
            return Err("所选模型不支持向量嵌入".into());
        }
        let client = provider_client(&conn, &provider)?;
        (model.model_id, provider, client)
    };
    let response = client
        .post(endpoint(&provider.base_url, &provider.embedding_path))
        .json(&serde_json::json!({"model": model_id, "input": texts}))
        .send()
        .await
        .map_err(|error| format!("Embedding 请求失败：{error}"))?;
    if !response.status().is_success() {
        return Err(format!("Embedding 服务返回 {}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    let data = value
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Embedding 响应缺少 data".to_string())?;
    let mut indexed = data
        .iter()
        .enumerate()
        .map(|(fallback_index, item)| {
            let index = item
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(fallback_index as u64) as usize;
            let vector = item
                .get("embedding")
                .and_then(Value::as_array)
                .ok_or_else(|| "Embedding 响应缺少向量".to_string())?
                .iter()
                .map(|number| {
                    number
                        .as_f64()
                        .map(|value| value as f32)
                        .ok_or_else(|| "Embedding 向量格式无效".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((index, vector))
        })
        .collect::<Result<Vec<_>, String>>()?;
    indexed.sort_by_key(|(index, _)| *index);
    let vectors = indexed
        .into_iter()
        .map(|(_, vector)| vector)
        .collect::<Vec<_>>();
    if vectors.len() != texts.len() {
        return Err("Embedding 返回数量与请求不一致".into());
    }
    Ok(vectors)
}

pub(crate) async fn rerank_documents(
    db_path: &Path,
    provider_model_id: &str,
    query: &str,
    documents: &[String],
) -> Result<Vec<(usize, f64)>, String> {
    let (model_id, provider, client) = {
        let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
        let (model, provider) = read_model_with_provider(&conn, provider_model_id)?;
        if model.model_role != "rerank" {
            return Err("所选模型不支持重排".into());
        }
        let client = provider_client(&conn, &provider)?;
        (model.model_id, provider, client)
    };
    let response = client
        .post(endpoint(&provider.base_url, &provider.rerank_path))
        .json(&serde_json::json!({"model": model_id, "query": query, "documents": documents, "top_n": documents.len()}))
        .send()
        .await
        .map_err(|error| format!("Rerank 请求失败：{error}"))?;
    if !response.status().is_success() {
        return Err(format!("Rerank 服务返回 {}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    let items = value
        .get("results")
        .or_else(|| value.get("data"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Rerank 响应缺少 results".to_string())?;
    items
        .iter()
        .map(|item| {
            let index =
                item.get("index")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "Rerank 响应缺少 index".to_string())? as usize;
            let score = item
                .get("relevance_score")
                .or_else(|| item.get("score"))
                .and_then(Value::as_f64)
                .ok_or_else(|| "Rerank 响应缺少 score".to_string())?;
            Ok((index, score))
        })
        .collect()
}

pub(crate) async fn chat_completion(
    db_path: &Path,
    provider_model_id: &str,
    messages: Vec<Value>,
) -> Result<String, String> {
    let (model_id, provider, client) = {
        let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
        let (model, provider) = read_model_with_provider(&conn, provider_model_id)?;
        if model.model_role != "chat" {
            return Err("所选模型不支持对话".into());
        }
        let client = provider_client(&conn, &provider)?;
        (model.model_id, provider, client)
    };
    let response = client
        .post(endpoint(&provider.base_url, &provider.chat_path))
        .json(&serde_json::json!({"model": model_id, "messages": messages, "temperature": 0.1, "stream": false}))
        .send()
        .await
        .map_err(|error| format!("对话请求失败：{error}"))?;
    if !response.status().is_success() {
        return Err(format!("对话服务返回 {}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "对话响应缺少内容".to_string())
}

pub(crate) async fn vision_describe(
    db_path: &Path,
    provider_model_id: &str,
    image_path: &Path,
) -> Result<String, String> {
    let (model_id, provider, client) = {
        let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
        let (model, provider) = read_model_with_provider(&conn, provider_model_id)?;
        if model.model_role != "vision" {
            return Err("所选模型不支持视觉理解".into());
        }
        let client = provider_client(&conn, &provider)?;
        (model.model_id, provider, client)
    };
    let mime = match image_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        _ => "image/png",
    };
    let image = std::fs::read(image_path).map_err(|error| error.to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(image);
    let response = client
        .post(endpoint(&provider.base_url, &provider.chat_path))
        .json(&serde_json::json!({
            "model": model_id,
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "请准确提取并描述图片中的文字、表格、图表和关键信息。不要猜测看不清的内容，只返回可用于知识库检索的客观中文描述。"},
                    {"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{encoded}")}}
                ]
            }],
            "temperature": 0.0,
            "stream": false
        }))
        .send()
        .await
        .map_err(|error| format!("Vision 请求失败：{error}"))?;
    if !response.status().is_success() {
        return Err(format!("Vision 服务返回 {}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            value
                .pointer("/choices/0/message/content")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
        })
        .unwrap_or_default();
    if content.trim().is_empty() {
        return Err("Vision 响应缺少内容".into());
    }
    Ok(content)
}

fn read_providers(conn: &Connection) -> Result<Vec<AiProvider>, String> {
    let mut stmt = conn
        .prepare("SELECT id FROM ai_providers WHERE archived_at IS NULL ORDER BY created_at")
        .map_err(|error| error.to_string())?;
    let ids = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    ids.iter().map(|id| read_provider(conn, id)).collect()
}

fn read_provider(conn: &Connection, id: &str) -> Result<AiProvider, String> {
    let mut provider = conn.query_row("SELECT id,name,provider_kind,base_url,chat_path,embedding_path,rerank_path,models_path,
        custom_headers,key_prefix,credential_ref IS NOT NULL,enabled,archived_at FROM ai_providers WHERE id=?1", params![id], |row| Ok(AiProvider {
        id: row.get(0)?, name: row.get(1)?, provider_kind: row.get(2)?, base_url: row.get(3)?, chat_path: row.get(4)?,
        embedding_path: row.get(5)?, rerank_path: row.get(6)?, models_path: row.get(7)?, custom_headers: row.get(8)?,
        key_prefix: row.get(9)?, has_key: row.get::<_, i64>(10)? == 1, enabled: row.get::<_, i64>(11)? == 1,
        archived_at: row.get(12)?, models: vec![] })).map_err(|error| error.to_string())?;
    provider.models = read_models(conn, id)?;
    Ok(provider)
}

fn read_models(conn: &Connection, provider_id: &str) -> Result<Vec<ProviderModel>, String> {
    let mut stmt = conn.prepare("SELECT id,provider_id,model_id,display_name,model_role,dimensions,enabled,archived_at
        FROM ai_provider_models WHERE provider_id=?1 AND archived_at IS NULL ORDER BY model_role,display_name").map_err(|error| error.to_string())?;
    let models = stmt
        .query_map(params![provider_id], map_model)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(models)
}

fn read_model(conn: &Connection, id: &str) -> Result<ProviderModel, String> {
    conn.query_row("SELECT id,provider_id,model_id,display_name,model_role,dimensions,enabled,archived_at FROM ai_provider_models WHERE id=?1", params![id], map_model)
        .map_err(|error| error.to_string())
}

fn map_model(row: &rusqlite::Row) -> rusqlite::Result<ProviderModel> {
    Ok(ProviderModel {
        id: row.get(0)?,
        provider_id: row.get(1)?,
        model_id: row.get(2)?,
        display_name: row.get(3)?,
        model_role: row.get(4)?,
        dimensions: row.get(5)?,
        enabled: row.get::<_, i64>(6)? == 1,
        archived_at: row.get(7)?,
    })
}

fn upsert_model(conn: &Connection, input: ProviderModelInput) -> Result<ProviderModel, String> {
    if !MODEL_ROLES.contains(&input.model_role.as_str()) {
        return Err("模型角色无效".into());
    }
    let provider_id = input.provider_id;
    let model_id = input.model_id;
    let model_role = input.model_role;
    let display_name = input.display_name.unwrap_or_else(|| model_id.clone());
    let timestamp = now();
    if let Some(id) = input.id {
        conn.execute("UPDATE ai_provider_models SET provider_id=?1,model_id=?2,display_name=?3,model_role=?4,dimensions=?5,enabled=?6,updated_at=?7 WHERE id=?8 AND archived_at IS NULL",
            params![provider_id,model_id,display_name,model_role,input.dimensions,input.enabled.unwrap_or(true),timestamp,id]).map_err(|error| error.to_string())?;
        return read_model(conn, &id);
    }
    let id = new_id();
    conn.execute("INSERT INTO ai_provider_models (id,provider_id,model_id,display_name,model_role,dimensions,enabled,created_at,updated_at)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)
        ON CONFLICT(provider_id,model_id,model_role) DO UPDATE SET display_name=excluded.display_name,dimensions=excluded.dimensions,
        enabled=excluded.enabled,archived_at=NULL,updated_at=excluded.updated_at", params![id,provider_id,model_id,
        display_name,model_role,input.dimensions,input.enabled.unwrap_or(true),timestamp])
        .map_err(|error| error.to_string())?;
    conn.query_row("SELECT id,provider_id,model_id,display_name,model_role,dimensions,enabled,archived_at FROM ai_provider_models
        WHERE provider_id=?1 AND model_id=?2 AND model_role=?3", params![provider_id,model_id,model_role], map_model).map_err(|error| error.to_string())
}

pub(crate) fn migrate_legacy_settings(db_path: &Path) -> Result<(), String> {
    let conn = Connection::open(db_path).map_err(|error| error.to_string())?;
    let get = |key: &str| -> Result<String, String> {
        conn.query_row(
            "SELECT value FROM settings WHERE key=?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())
        .map(|value| value.unwrap_or_default())
    };
    let api_key = get("aiApiKey")?;
    if api_key.trim().is_empty() {
        return Ok(());
    }
    let legacy_url = get("aiBaseUrl")?;
    let model_id = get("aiModel")?;
    let (base_url, chat_path) = split_legacy_chat_url(&legacy_url)?;
    let provider_id = "provider-custom";
    let credential_ref = format!("provider:{provider_id}");
    Entry::new(KEYRING_SERVICE, &credential_ref)
        .map_err(|error| error.to_string())?
        .set_password(api_key.trim())
        .map_err(|error| format!("迁移旧 API Key 到系统凭据失败：{error}"))?;
    let prefix: String = api_key.trim().chars().take(6).collect();
    conn.execute("UPDATE ai_providers SET base_url=?1,chat_path=?2,credential_ref=?3,key_prefix=?4,updated_at=?5 WHERE id=?6",
        params![base_url,chat_path,credential_ref,prefix,now(),provider_id]).map_err(|error| error.to_string())?;
    if !model_id.trim().is_empty() {
        let model = upsert_model(
            &conn,
            ProviderModelInput {
                id: None,
                provider_id: provider_id.into(),
                model_id: model_id.clone(),
                display_name: Some(model_id),
                model_role: "chat".into(),
                dimensions: None,
                enabled: Some(true),
            },
        )?;
        conn.execute("UPDATE ai_model_defaults SET provider_model_id=?1,updated_at=?2 WHERE model_role='chat'", params![model.id,now()]).map_err(|error| error.to_string())?;
    }
    conn.execute("UPDATE settings SET value='' WHERE key='aiApiKey'", [])
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn split_legacy_chat_url(value: &str) -> Result<(String, String), String> {
    let url = reqwest::Url::parse(value).map_err(|_| "旧 AI Base URL 格式无效".to_string())?;
    let origin = url.origin().ascii_serialization();
    let path = if url.path().is_empty() {
        "/v1/chat/completions".to_string()
    } else {
        url.path().to_string()
    };
    Ok((origin, path))
}

fn validate_provider_input(input: &ProviderInput) -> Result<(), String> {
    if input.name.trim().is_empty() || input.base_url.trim().is_empty() {
        return Err("服务商名称和 Base URL 不能为空".into());
    }
    if !PROVIDER_KINDS.contains(&input.provider_kind.as_str()) {
        return Err("服务商类型无效".into());
    }
    reqwest::Url::parse(&input.base_url).map_err(|_| "Base URL 格式无效".to_string())?;
    Ok(())
}
fn validate_headers_json(value: &str) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(value).map_err(|_| "自定义请求头必须是 JSON 对象".to_string())?;
    if !parsed.is_object() {
        return Err("自定义请求头必须是 JSON 对象".into());
    }
    Ok(parsed.to_string())
}
fn trim_base(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}
fn infer_role(model: &str) -> &'static str {
    let value = model.to_ascii_lowercase();
    if value.contains("rerank") {
        "rerank"
    } else if value.contains("embed") || value.contains("bge") {
        "embedding"
    } else if value.contains("vision") || value.contains("vl") {
        "vision"
    } else {
        "chat"
    }
}
