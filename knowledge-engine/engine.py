"""FastNote document extraction sidecar using JSON-RPC over JSON Lines."""

from __future__ import annotations

import csv
import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path


def configure_stdio() -> None:
    for stream in (sys.stdin, sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="strict")


def page(text: str, *, page_number=None, slide_number=None, heading=None, source="text") -> dict:
    return {
        "text": text.strip(),
        "pageNumber": page_number,
        "slideNumber": slide_number,
        "heading": heading,
        "source": source,
        "regions": {},
    }


def extract_plain(path: Path) -> tuple[str, list[dict]]:
    text = path.read_text(encoding="utf-8", errors="replace")
    if path.suffix.lower() == ".html":
        text = html.unescape(re.sub(r"<[^>]+>", " ", text))
    return "stdlib-text", [page(text)]


def extract_docx(path: Path) -> tuple[str, list[dict]]:
    with zipfile.ZipFile(path) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    paragraphs = []
    for node in root.iter():
        if node.tag.endswith("}t") and node.text:
            paragraphs.append(node.text)
        elif node.tag.endswith("}p"):
            paragraphs.append("\n")
    return "docx-ooxml", [page("".join(paragraphs))]


def extract_pptx(path: Path) -> tuple[str, list[dict]]:
    pages = []
    with zipfile.ZipFile(path) as archive:
        names = sorted(
            (name for name in archive.namelist() if re.fullmatch(r"ppt/slides/slide\d+\.xml", name)),
            key=lambda name: int(re.search(r"\d+", name).group()),
        )
        for index, name in enumerate(names, 1):
            root = ET.fromstring(archive.read(name))
            text = "\n".join(node.text for node in root.iter() if node.tag.endswith("}t") and node.text)
            pages.append(page(text, slide_number=index))
    return "pptx-ooxml", pages


def extract_pdf(path: Path) -> tuple[str, list[dict]]:
    try:
        from docling.document_converter import DocumentConverter

        result = DocumentConverter().convert(str(path))
        return "docling", [page(result.document.export_to_markdown())]
    except ImportError:
        try:
            from pypdf import PdfReader
        except ImportError as exc:
            raise RuntimeError("PDF 解析需要安装 docling 或 pypdf") from exc
        reader = PdfReader(str(path))
        if reader.is_encrypted:
            raise RuntimeError("PDF 已加密，暂时无法解析")
        return "pypdf", [page(item.extract_text() or "", page_number=index) for index, item in enumerate(reader.pages, 1)]


def extract_image(path: Path) -> tuple[str, list[dict]]:
    try:
        from paddleocr import PaddleOCR
    except ImportError:
        return "ocr-unavailable", [page("", page_number=1, source="ocr")]
    result = PaddleOCR(use_doc_orientation_classify=True, use_doc_unwarping=True, use_textline_orientation=True).predict(str(path))
    lines = []
    for item in result:
        payload = item.json if hasattr(item, "json") else item
        if isinstance(payload, str):
            payload = json.loads(payload)
        lines.extend(payload.get("rec_texts", []))
    return "paddleocr", [page("\n".join(lines), page_number=1, source="ocr")]


def convert_legacy(path: Path) -> Path:
    executable = shutil.which("soffice") or shutil.which("libreoffice")
    if not executable:
        raise RuntimeError("旧版 DOC/PPT 需要安装 LibreOffice 后才能转换")
    output_dir = Path(tempfile.mkdtemp(prefix="fastnote-office-"))
    target_format = "docx" if path.suffix.lower() == ".doc" else "pptx"
    subprocess.run([executable, "--headless", "--convert-to", target_format, "--outdir", str(output_dir), str(path)], check=True, capture_output=True)
    result = output_dir / f"{path.stem}.{target_format}"
    if not result.exists():
        raise RuntimeError("LibreOffice 转换未生成目标文件")
    return result


def extract(path: Path) -> tuple[str, list[dict]]:
    suffix = path.suffix.lower()
    if suffix in {".txt", ".md", ".html", ".csv", ".json"}:
        return extract_plain(path)
    if suffix in {".doc", ".ppt"}:
        path = convert_legacy(path)
        suffix = path.suffix.lower()
    if suffix == ".docx":
        return extract_docx(path)
    if suffix == ".pptx":
        return extract_pptx(path)
    if suffix == ".pdf":
        return extract_pdf(path)
    if suffix in {".png", ".jpg", ".jpeg", ".webp", ".tiff", ".bmp"}:
        return extract_image(path)
    raise RuntimeError(f"不支持的文件格式：{suffix}")


def handle(request: dict) -> dict:
    request_id = request.get("id")
    method = request.get("method")
    if method == "health":
        return {"id": request_id, "result": {"status": "ok"}}
    if method == "cancel_job":
        return {"id": request_id, "result": {"cancelled": True}}
    if method != "extract_document":
        raise RuntimeError(f"未知方法：{method}")
    params = request.get("params", {})
    document = Path(params["documentPath"]).resolve(strict=True)
    cache_dir = Path(params["cacheDir"]).resolve()
    cache_dir.mkdir(parents=True, exist_ok=True)
    parser_name, pages = extract(document)
    manifest = {"parserName": parser_name, "pageCount": len(pages), "pages": pages}
    manifest_path = cache_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False), encoding="utf-8")
    return {"id": request_id, "result": {"manifestPath": str(manifest_path)}}


def main() -> None:
    configure_stdio()
    for line in sys.stdin:
        try:
            request = json.loads(line)
            response = handle(request)
        except Exception as exc:
            response = {"id": request.get("id") if "request" in locals() else None, "error": {"message": str(exc)}}
        print(json.dumps(response, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
