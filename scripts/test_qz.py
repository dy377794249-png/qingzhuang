#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""qz.py 的纯逻辑单元测试（标准库 unittest，无需联网）。"""
import copy
import unittest

import qz


def base_app():
    return {
        "id": "demo-app",
        "name": "示例软件",
        "vendor": "示例厂商",
        "category": "系统工具",
        "version": "1.0.0",
        "size": 10,
        "installer": "nsis",
        "silentArgs": ["/S"],
        "dirArgs": [],
        "detect": {"keyName": "DemoApp", "displayName": "示例软件"},
        "url": "https://example.com/Setup.exe",
        "mirrors": [],
        "homepage": "https://example.com/",
        "status": "verified",
        "note": "",
    }


class ValidateAppTest(unittest.TestCase):
    def test_base_app_is_valid(self):
        self.assertEqual(qz.validate_app(base_app(), "demo-app"), [])

    def test_id_must_match_filename(self):
        errs = qz.validate_app(base_app(), "other")
        self.assertTrue(any("文件名" in e for e in errs))

    def test_sha256_optional_and_format_checked(self):
        app = base_app()
        self.assertEqual(qz.validate_app(app, "demo-app"), [])
        app["sha256"] = "A" * 64
        self.assertEqual(qz.validate_app(app, "demo-app"), [])
        app["sha256"] = "abc"
        errs = qz.validate_app(app, "demo-app")
        self.assertTrue(any("sha256" in e for e in errs))
        app["sha256"] = "g" * 64
        errs = qz.validate_app(app, "demo-app")
        self.assertTrue(any("sha256" in e for e in errs))

    def test_unknown_field_rejected(self):
        app = base_app()
        app["typo"] = 1
        errs = qz.validate_app(app, "demo-app")
        self.assertTrue(any("规则外的字段" in e for e in errs))

    def test_filename_optional_and_format_checked(self):
        app = base_app()
        self.assertEqual(qz.validate_app(app, "demo-app"), [])
        app["fileName"] = "GuoHeView_v3.6.0.141-安装包.exe"
        self.assertEqual(qz.validate_app(app, "demo-app"), [])
        app["fileName"] = "sub/Installer.exe"
        self.assertTrue(any("fileName" in e for e in qz.validate_app(app, "demo-app")))
        app["fileName"] = "Installer"
        self.assertTrue(any("fileName" in e for e in qz.validate_app(app, "demo-app")))

    def test_portable_cannot_have_dir_args(self):
        app = base_app()
        app["installer"] = "portable"
        app["dirArgs"] = ["/D={dir}"]
        errs = qz.validate_app(app, "demo-app")
        self.assertTrue(any("portable" in e for e in errs))


class CanonicalTest(unittest.TestCase):
    def test_sha256_canonicalized_to_lowercase_and_empty_by_default(self):
        app = base_app()
        self.assertEqual(qz.canonical_item(app)["sha256"], "")
        app["sha256"] = "A" * 64
        self.assertEqual(qz.canonical_item(app)["sha256"], "a" * 64)

    def test_file_form_omits_empty_optional_fields(self):
        form = qz.file_form(qz.canonical_item(base_app()))
        self.assertNotIn("sha256", form)
        app = base_app()
        app["sha256"] = "b" * 64
        form = qz.file_form(qz.canonical_item(app))
        self.assertEqual(form["sha256"], "b" * 64)

    def test_sha256_invalid_value_not_accepted(self):
        app = copy.deepcopy(base_app())
        app["sha256"] = "1234"
        self.assertTrue(qz.validate_app(app, "demo-app"))

    def test_filename_canonicalized_and_omitted_when_empty(self):
        self.assertEqual(qz.canonical_item(base_app())["fileName"], "")
        form = qz.file_form(qz.canonical_item(base_app()))
        self.assertNotIn("fileName", form)
        app = base_app()
        app["fileName"] = "Setup-安装包.exe"
        form = qz.file_form(qz.canonical_item(app))
        self.assertEqual(form["fileName"], "Setup-安装包.exe")


if __name__ == "__main__":
    unittest.main()