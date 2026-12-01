import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import sdk_coverage as sdk
from verify_registration import equal, normalize_registration, registration_fingerprints


def symbol(name, kind, uid=None):
    path = name.split(".")
    return {"identifier": {"precise": uid or name}, "pathComponents": path,
            "kind": {"identifier": "swift." + kind},
            "declarationFragments": [{"kind": "identifier", "spelling": path[-1]}]}


class SDKCoverageTests(unittest.TestCase):
    def test_new_parameter_result_summary_and_protocol_are_unclassified(self):
        roots = ["AppIntent", "AppEntity", "AppEnum", "EntityQuery"]
        symbols = [symbol("IntentResult", "protocol"), symbol("ParameterSummary", "protocol"),
                   symbol("KnownResult", "protocol"), symbol("FutureResult", "protocol"),
                   symbol("NewSummary", "struct"), symbol("IntentParameter.init(title:future:)", "init"),
                   *(symbol(root, "protocol") for root in roots), symbol("FutureIntent", "protocol"),
                   symbol("_PrivateIntent", "protocol"), symbol("ConformingIntent", "struct"),
                   symbol("AppSchema.VisualIntelligenceEntity.photo", "property"),
                   symbol("AssistantSchemas.VisualIntelligenceEntity.photo", "property", "old"),
                   symbol("AppSchema.Kind", "protocol"), symbol("FutureMacro(schema:)", "macro")]
        # Never's conformance arrives as an edge from a symbol in another module.
        edges = [("KnownResult", "IntentResult"), ("FutureResult", "KnownResult"), ("NewSummary", "ParameterSummary"),
                 ("FutureIntent", "AppIntent"), ("_PrivateIntent", "AppIntent"), ("ConformingIntent", "AppIntent"),
                 ("s:s5NeverO", "AppIntent")]
        keys, declarations = sdk.inventory([{"symbols": symbols, "relationships": [
            {"kind": "conformsTo", "source": src, "target": dst} for src, dst in edges]}])
        self.assertFalse({"protocol._PrivateIntent", "protocol.ConformingIntent"} & keys)
        unknown = {"parameter.future", "result.FutureResult", "summary.NewSummary", "protocol.FutureIntent",
                   "schema.entity.visualIntelligence.photo", "macro.FutureMacro(schema:)"}
        self.assertTrue(unknown <= keys)
        with patch.object(sdk, "checklist", return_value=dict.fromkeys(keys - unknown, "Match")):
            with self.assertRaises(ValueError) as failed:
                sdk.check(keys, declarations, sdk.BASELINE)
        for name in unknown:
            self.assertIn("Unclassified SDK declaration: " + name, str(failed.exception))

    def test_content_type_table_matches_the_sdk_members(self):
        graph = {"symbols": [
            {"pathComponents": ["UTType", "item"], "kind": {"identifier": "swift.type.property"},
             "availability": [{"domain": "macOS", "introduced": {"major": 11}}, {"domain": "iOS", "introduced": {"major": 14}}]},
            {"pathComponents": ["UTType", "init(filenameExtension:)"], "kind": {"identifier": "swift.init"}}]}
        self.assertEqual(sdk.sdk_content_types([graph]), {"item": 14})
        table = ('("item", "public.item", 0, Some(0), Some(0)),\n'
                 '("markdown", "net.daringfireball.markdown", 27, None, Some(50)),\n'
                 '(\n    "jpegxl",\n    "public.jpeg-xl",\n    0,\n    None,\n    None,\n),')
        self.assertEqual(sdk.content_types(table)["markdown"], ("net.daringfireball.markdown", 27, None, 50))
        members = {"item": 14, "markdown": 27, "jpegxl": 18}
        sdk.check_content_types(members, table, "27.2")
        # An older SDK has no constant introduced after it.
        sdk.check_content_types({"item": 14, "jpegxl": 18}, table, "26.5")
        with self.assertRaisesRegex(ValueError, "UTType.csv is not in"):
            sdk.check_content_types({**members, "csv": 28}, table, "28.0")
        with self.assertRaisesRegex(ValueError, "UTType.markdown is missing"):
            sdk.check_content_types({"item": 14, "jpegxl": 18}, table, "27.2")
        with self.assertRaisesRegex(ValueError, "UTType.markdown is iOS 26"):
            sdk.check_content_types({**members, "markdown": 26}, table, "27.2")

    def test_new_overload_with_previously_classified_labels_fails(self):
        name = "IntentParameter.init(title:)"
        with tempfile.TemporaryDirectory() as tmp:
            with patch.object(sdk, "checklist", return_value={"parameter.title": "Match"}):
                keys = {"parameter.title"}
                sdk.check(keys, {name: {"one"}}, "26.5", update=True, directory=Path(tmp))
                with self.assertRaisesRegex(ValueError, "SDK overloads changed"):
                    sdk.check(keys, {name: {"one", "two"}}, "26.6", directory=Path(tmp))

    def test_unreviewed_sdk_requires_a_baseline(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "No reviewed"):
                sdk.reviewed_baseline("26.5", "signatures.txt", Path(tmp))
            (Path(tmp) / "sdk-26.5-signatures.txt").touch()
            with self.assertRaisesRegex(ValueError, "No reviewed"):
                sdk.reviewed_baseline(sdk.BASELINE, "signatures.txt", Path(tmp))

    def test_native_registration_change_is_detected_even_if_linux_matches(self):
        native = json.loads((sdk.HERE / "ResultProtocols.actionsdata").read_text())
        expected = json.loads((sdk.HERE / "sdk-27.2-registration.json").read_text())["ResultProtocols"]
        with tempfile.TemporaryDirectory() as tmp, patch.dict("verify_registration.PROBES", {"ResultProtocols": None}, clear=True):
            probe = Path(tmp) / "ResultProtocols"
            probe.mkdir()
            version = probe / "version.json"
            registration = probe / "extract.actionsdata"
            version.write_text(json.dumps({"version": "3.0", "toolsVersion": "next-build"}))
            registration.write_text(json.dumps(native))
            self.assertEqual(registration_fingerprints(probe.parent, "next-build")["ResultProtocols"], expected)
            native["newRegistryField"] = True
            registration.write_text(json.dumps(native))
            self.assertNotEqual(registration_fingerprints(probe.parent, "next-build")["ResultProtocols"], expected)
            with self.assertRaisesRegex(ValueError, "toolsVersion"):
                registration_fingerprints(probe.parent, "wrong-build")

    def test_complete_registration_detects_flags_and_other_schema_changes(self):
        native = json.loads((sdk.HERE / "ResultProtocols.actionsdata").read_text())
        actual = json.loads(json.dumps(native))
        actual["generator"] = {"name": "sweetpad", "version": "test"}
        equal("generator identity", normalize_registration(native), normalize_registration(actual))
        actual["actions"]["InteractiveResultProbe"]["outputFlags"] = 0
        actual["actions"]["ConfirmationSnippet"]["generator"] = {"unexpected": True}
        actual["newRegistrationField"] = []
        with self.assertRaises(ValueError) as failed:
            equal("registration", normalize_registration(native), normalize_registration(actual))
        for path in ["/InteractiveResultProbe/outputFlags", "/ConfirmationSnippet/generator", "/newRegistrationField"]:
            self.assertIn(path, str(failed.exception))


if __name__ == "__main__":
    unittest.main()
