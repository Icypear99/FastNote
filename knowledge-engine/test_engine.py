import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

import engine


class EngineTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def tearDown(self):
        self.temp.cleanup()

    def test_health(self):
        self.assertEqual(engine.handle({"id": "1", "method": "health"})["result"]["status"], "ok")

    def test_json_rpc_output_is_utf8_when_parent_uses_gbk(self):
        environment = os.environ.copy()
        environment["PYTHONIOENCODING"] = "gbk"
        request = json.dumps({"id": "encoding", "method": "未知操作"}, ensure_ascii=False).encode("utf-8") + b"\n"
        result = subprocess.run(
            [sys.executable, str(Path(engine.__file__))],
            input=request,
            capture_output=True,
            check=True,
            env=environment,
        )
        response = json.loads(result.stdout.decode("utf-8"))
        self.assertEqual(response["id"], "encoding")
        self.assertIn("未知方法", response["error"]["message"])

    def test_extract_utf8_text_to_manifest(self):
        source = self.root / "中文.md"
        source.write_text("# 标题\n准确的本地知识。", encoding="utf-8")
        response = engine.handle({"id": "2", "method": "extract_document", "params": {"documentPath": str(source), "cacheDir": str(self.root / "cache")}})
        manifest = json.loads(Path(response["result"]["manifestPath"]).read_text(encoding="utf-8"))
        self.assertIn("准确的本地知识", manifest["pages"][0]["text"])

    def test_extract_docx(self):
        source = self.root / "sample.docx"
        with zipfile.ZipFile(source, "w") as archive:
            archive.writestr("word/document.xml", '<w:document xmlns:w="urn:w"><w:body><w:p><w:r><w:t>Word 内容</w:t></w:r></w:p></w:body></w:document>')
        parser, pages = engine.extract_docx(source)
        self.assertEqual(parser, "docx-ooxml")
        self.assertIn("Word 内容", pages[0]["text"])

    def test_extract_pptx_preserves_slide_boundary(self):
        source = self.root / "sample.pptx"
        with zipfile.ZipFile(source, "w") as archive:
            archive.writestr("ppt/slides/slide1.xml", '<p:sld xmlns:p="urn:p" xmlns:a="urn:a"><a:t>第一页</a:t></p:sld>')
            archive.writestr("ppt/slides/slide2.xml", '<p:sld xmlns:p="urn:p" xmlns:a="urn:a"><a:t>第二页</a:t></p:sld>')
        _, pages = engine.extract_pptx(source)
        self.assertEqual([item["slideNumber"] for item in pages], [1, 2])

    def test_corrupt_office_file_has_explicit_error(self):
        source = self.root / "broken.docx"
        source.write_bytes(b"not-a-zip")
        with self.assertRaises(zipfile.BadZipFile):
            engine.extract_docx(source)


if __name__ == "__main__":
    unittest.main()
