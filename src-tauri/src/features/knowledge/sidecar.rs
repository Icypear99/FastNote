use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtractManifest {
    pub(crate) parser_name: String,
    pub(crate) page_count: usize,
    pub(crate) pages: Vec<ExtractPage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtractPage {
    pub(crate) text: String,
    pub(crate) page_number: Option<i64>,
    pub(crate) slide_number: Option<i64>,
    pub(crate) heading: Option<String>,
    pub(crate) source: String,
    pub(crate) regions: serde_json::Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpcResponse {
    result: Option<RpcResult>,
    error: Option<RpcError>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpcResult {
    manifest_path: String,
}

#[derive(Debug, Deserialize)]
struct RpcError {
    message: String,
}

pub(crate) fn extract_document(
    document_path: &Path,
    cache_root: &Path,
    job_id: &str,
) -> Result<(ExtractManifest, String), String> {
    let cache_dir = cache_root.join(job_id);
    std::fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let request=serde_json::json!({"id":job_id,"method":"extract_document","params":{"documentPath":document_path,"cacheDir":cache_dir}}).to_string();
    let mut command = sidecar_command()?;
    command
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    #[cfg(target_os = "windows")]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动知识解析引擎失败：{e}"))?;
    child
        .stdin
        .as_mut()
        .ok_or_else(|| "解析引擎标准输入不可用".to_string())?
        .write_all(format!("{request}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "解析引擎异常退出：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let stdout =
        String::from_utf8(output.stdout).map_err(|e| format!("解析引擎输出不是 UTF-8：{e}"))?;
    let response = stdout
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<RpcResponse>(line).ok())
        .ok_or_else(|| "解析引擎未返回有效的 JSON-RPC 结果".to_string())?;
    if let Some(error) = response.error {
        return Err(error.message);
    }
    let result = response
        .result
        .ok_or_else(|| "解析引擎响应缺少 result".to_string())?;
    let manifest_path = PathBuf::from(&result.manifest_path);
    if !manifest_path.starts_with(&cache_dir) {
        return Err("解析缓存路径越界".into());
    }
    let content = std::fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let manifest = serde_json::from_str(&content).map_err(|e| format!("解析清单无效：{e}"))?;
    Ok((manifest, result.manifest_path))
}

fn sidecar_command() -> Result<Command, String> {
    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            for name in [
                "knowledge-engine.exe",
                "knowledge-engine-x86_64-pc-windows-msvc.exe",
            ] {
                let packaged = dir.join(name);
                if packaged.exists() {
                    return Ok(Command::new(packaged));
                }
            }
        }
    }
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("knowledge-engine")
        .join("engine.py");
    if script.exists() {
        let mut command = Command::new("python");
        command.arg(script);
        return Ok(command);
    }
    Err("未找到 knowledge-engine；请重新安装桌面端组件".into())
}
