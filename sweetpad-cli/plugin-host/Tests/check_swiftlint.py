"""Verify SwiftLint target membership through the Linux CLI using the iOS Simulator SDK."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def check(binary, project, derived_data):
    member = project / "Project/Tests/Member.swift"
    outside = project / "Project/App/Outside.swift"
    clean = member.read_text()
    violation = "func checkedValue(_ value: Int?) -> Int { value! }\n"
    for location in ("outside", "inside"):
        member.write_text(clean + (violation if location == "inside" else ""))
        outside.write_text(violation if location == "outside" else "")
        run = subprocess.run(
            [binary, "test", "build", "--project", "LintProbe.xcodeproj", "--scheme", "LintProbe",
             "--destination", "generic/platform=iOS Simulator,arch=arm64", "--non-interactive", "--json",
             "--", "-derivedDataPath", derived_data, "CODE_SIGNING_ALLOWED=NO"],
            cwd=project, capture_output=True, text=True, timeout=600,
        )
        result = json.loads(run.stdout)
        if location == "outside":
            assert run.returncode == 0 and result["data"]["built"], result
        else:
            message = result["error"]["message"]
            assert run.returncode and all(text in message for text in
                                          ("Member.swift", "force_unwrapping", "SwiftLint exited with status 2")), result
        print(f"violation {location} AppTests: exit {run.returncode}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--derived-data", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        project = root / "Lint"
        shutil.copytree(Path(__file__).with_name("SwiftLint"), project)
        check(args.binary.resolve(), project, (args.derived_data or root / "DerivedData").resolve())
