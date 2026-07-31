use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use walkdir::{DirEntry, WalkDir};

use crate::state::AppState;
use crate::utils::{new_id, now};

const MAX_FILE_SIZE: u64 = 200 * 1024 * 1024;
const SUPPORTED_EXTENSIONS: [&str; 16] = [
    "pdf", "doc", "docx", "ppt", "pptx", "txt", "md", "html", "csv", "json", "png", "jpg", "jpeg",
    "webp", "tiff", "bmp",
];
const IGNORED_DIRECTORIES: [&str; 7] = [
    ".git",
    "node_modules",
    "target",
    "dist",
    ".venv",
    "venv",
    "__pycache__",
];

pub(crate) fn add_files(
    state: &AppState,
    kb_id: &str,
    paths: Vec<String>,
) -> Result<usize, String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    ensure_base(&conn, kb_id)?;
    let mut count = 0;
    for raw in paths {
        let source = canonical_file(&raw)?;
        validate_file(&source)?;
        let source_id = new_id();
        let managed_dir = state.knowledge_source_root.join(kb_id).join(&source_id);
        fs::create_dir_all(&managed_dir).map_err(|e| e.to_string())?;
        let file_name = source.file_name().ok_or_else(|| "文件名无效".to_string())?;
        let managed = managed_dir.join(file_name);
        fs::copy(&source, &managed).map_err(|e| format!("复制文件失败：{e}"))?;
        let timestamp = now();
        conn.execute("INSERT INTO knowledge_source_roots (id,knowledge_base_id,source_kind,source_path,managed_path,recursive,watch_enabled,status,last_scanned_at,created_at,updated_at) VALUES (?1,?2,'file',?3,?4,0,0,'ready',?5,?5,?5)",params![source_id,kb_id,source.to_string_lossy(),managed.to_string_lossy(),timestamp]).map_err(|e|e.to_string())?;
        if upsert_document(&conn, kb_id, &source_id, &managed)? {
            count += 1;
        }
    }
    Ok(count)
}

pub(crate) fn add_directory(state: &AppState, kb_id: &str, path: String) -> Result<usize, String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    ensure_base(&conn, kb_id)?;
    let root = fs::canonicalize(&path).map_err(|e| format!("目录不可访问：{e}"))?;
    if !root.is_dir() {
        return Err("选择的路径不是目录".into());
    }
    let source_id = new_id();
    let timestamp = now();
    conn.execute("INSERT INTO knowledge_source_roots (id,knowledge_base_id,source_kind,source_path,recursive,watch_enabled,status,created_at,updated_at) VALUES (?1,?2,'directory',?3,1,1,'scanning',?4,?4)",params![source_id,kb_id,root.to_string_lossy(),timestamp]).map_err(|e|e.to_string())?;
    scan_source(&conn, &source_id, kb_id, &root)
}

pub(crate) fn rescan_all(state: &AppState, kb_id: &str) -> Result<usize, String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    let roots = {
        let mut stmt=conn.prepare("SELECT id,source_path FROM knowledge_source_roots WHERE knowledge_base_id=?1 AND source_kind='directory' AND archived_at IS NULL").map_err(|e|e.to_string())?;
        let values = stmt
            .query_map(params![kb_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    PathBuf::from(r.get::<_, String>(1)?),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        values
    };
    let mut count = 0;
    for (id, path) in roots {
        count += scan_source(&conn, &id, kb_id, &path)?;
    }
    Ok(count)
}

pub(crate) fn rescan_watched(state: &AppState) -> Result<usize, String> {
    let conn = Connection::open(&state.db_path).map_err(|e| e.to_string())?;
    let roots = {
        let mut stmt=conn.prepare("SELECT id,knowledge_base_id,source_path FROM knowledge_source_roots WHERE source_kind='directory' AND watch_enabled=1 AND archived_at IS NULL").map_err(|e|e.to_string())?;
        let values = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    PathBuf::from(r.get::<_, String>(2)?),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        values
    };
    let mut count = 0;
    for (id, kb, path) in roots {
        count += scan_source(&conn, &id, &kb, &path)?;
    }
    Ok(count)
}

fn scan_source(
    conn: &Connection,
    source_id: &str,
    kb_id: &str,
    root: &Path,
) -> Result<usize, String> {
    if !root.exists() {
        conn.execute(
            "UPDATE knowledge_source_roots SET status='missing',updated_at=?1 WHERE id=?2",
            params![now(), source_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("UPDATE knowledge_documents SET status='missing',updated_at=?1 WHERE source_root_id=?2 AND archived_at IS NULL",params![now(),source_id]).map_err(|e|e.to_string())?;
        return Ok(0);
    }
    let mut seen = HashSet::new();
    let mut changed = 0;
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(allowed_entry)
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if validate_file(path).is_err() {
            continue;
        }
        let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
        if !canonical.starts_with(root) {
            continue;
        }
        seen.insert(canonical.to_string_lossy().to_string());
        if upsert_document(conn, kb_id, source_id, &canonical)? {
            changed += 1;
        }
    }
    let existing = {
        let mut stmt=conn.prepare("SELECT id,source_path FROM knowledge_documents WHERE source_root_id=?1 AND archived_at IS NULL").map_err(|e|e.to_string())?;
        let values = stmt
            .query_map(params![source_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        values
    };
    for (id, path) in existing {
        if !seen.contains(&path) {
            conn.execute(
                "UPDATE knowledge_documents SET status='missing',updated_at=?1 WHERE id=?2",
                params![now(), id],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    let timestamp = now();
    conn.execute("UPDATE knowledge_source_roots SET status='ready',last_scanned_at=?1,updated_at=?1 WHERE id=?2",params![timestamp,source_id]).map_err(|e|e.to_string())?;
    Ok(changed)
}

fn upsert_document(
    conn: &Connection,
    kb_id: &str,
    source_id: &str,
    path: &Path,
) -> Result<bool, String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    let hash = sha256(path)?;
    let path_text = path.to_string_lossy().to_string();
    let previous:Option<(String,String)>=conn.query_row("SELECT id,content_hash FROM knowledge_documents WHERE knowledge_base_id=?1 AND source_path=?2",params![kb_id,path_text],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
    let changed = previous
        .as_ref()
        .map(|(_, old)| old != &hash)
        .unwrap_or(true);
    let id = previous.map(|(id, _)| id).unwrap_or_else(new_id);
    let timestamp = now();
    let modified = metadata
        .modified()
        .ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .map(|v| v.as_secs().to_string())
        .unwrap_or_default();
    conn.execute("INSERT INTO knowledge_documents (id,knowledge_base_id,source_root_id,display_name,source_path,mime_type,size_bytes,modified_at,content_hash,status,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'pending',?10,?10) ON CONFLICT(knowledge_base_id,source_path) DO UPDATE SET source_root_id=excluded.source_root_id,display_name=excluded.display_name,mime_type=excluded.mime_type,size_bytes=excluded.size_bytes,modified_at=excluded.modified_at,content_hash=excluded.content_hash,status=CASE WHEN knowledge_documents.content_hash<>excluded.content_hash OR knowledge_documents.status='missing' THEN 'pending' ELSE knowledge_documents.status END,index_error=NULL,updated_at=excluded.updated_at",params![id,kb_id,source_id,path.file_name().unwrap_or_default().to_string_lossy(),path_text,mime_type(path),metadata.len() as i64,modified,hash,timestamp]).map_err(|e|e.to_string())?;
    if changed {
        queue_job(conn, kb_id, &id)?;
    }
    Ok(changed)
}

pub(crate) fn queue_job(conn: &Connection, kb_id: &str, document_id: &str) -> Result<(), String> {
    let exists:i64=conn.query_row("SELECT EXISTS(SELECT 1 FROM knowledge_index_jobs WHERE document_id=?1 AND status IN ('pending','processing'))",params![document_id],|r|r.get(0)).map_err(|e|e.to_string())?;
    if exists == 0 {
        let timestamp = now();
        conn.execute("INSERT INTO knowledge_index_jobs (id,knowledge_base_id,document_id,job_type,status,created_at,updated_at) VALUES (?1,?2,?3,'index','pending',?4,?4)",params![new_id(),kb_id,document_id,timestamp]).map_err(|e|e.to_string())?;
    }
    Ok(())
}

fn allowed_entry(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    if entry.depth() > 0 && name.starts_with('.') {
        return false;
    }
    !(entry.file_type().is_dir()
        && IGNORED_DIRECTORIES
            .iter()
            .any(|ignored| name.eq_ignore_ascii_case(ignored)))
}
fn canonical_file(raw: &str) -> Result<PathBuf, String> {
    let path = fs::canonicalize(raw).map_err(|e| format!("文件不可访问：{e}"))?;
    if !path.is_file() {
        return Err("选择的路径不是文件".into());
    }
    Ok(path)
}
fn validate_file(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("不支持符号链接文件".into());
    }
    if metadata.len() > MAX_FILE_SIZE {
        return Err("单文件不能超过 200 MB".into());
    }
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!("不支持 .{ext} 文件"));
    }
    Ok(())
}
fn sha256(path: &Path) -> Result<String, String> {
    sha256_reader(fs::File::open(path).map_err(|e| e.to_string())?)
}

fn sha256_reader(mut reader: impl Read) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
fn mime_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "html" => "text/html",
        "csv" => "text/csv",
        "json" => "application/json",
        "md" => "text/markdown",
        _ => "text/plain",
    }
}
fn ensure_base(conn: &Connection, id: &str) -> Result<(), String> {
    let exists: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM knowledge_bases WHERE id=?1 AND archived_at IS NULL)",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        Err("知识库不存在".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::sha256_reader;

    #[test]
    fn hashes_content_with_a_heap_backed_buffer() {
        let hash = sha256_reader(Cursor::new(b"abc")).expect("hash should succeed");
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
