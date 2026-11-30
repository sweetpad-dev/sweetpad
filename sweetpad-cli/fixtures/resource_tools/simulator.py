"""Compare Linux-built fixtures with Xcode in UIKit. Pass --comaps to include the pinned corpus."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET

from compile import (CATALOGS, COMAPS_ICONS, FIXTURES, IOS_TARGET, NAVIGATION, WIDGET,
                     compile_fixtures, compile_image_bundle, write_bundle_info)

HERE = Path(__file__).resolve().parent
COMAPS = FIXTURES / "comaps"
COMAPS_BUNDLE_ID = "dev.sweetpad.CoMapsProbe"


def xcrun(*args):
    return subprocess.check_output(["xcrun", *args], text=True).strip()


def create_iphone(simctl):
    devices = json.loads(xcrun(*simctl, "list", "devices", "available", "-j"))["devices"]
    for runtime, entries in reversed(list(devices.items())):
        _, _, version = runtime.partition(".iOS-")
        if not version or int(version.split("-")[0]) < 17:
            continue
        for device in entries:
            model = device["deviceTypeIdentifier"]
            if ".iPhone-" in model:
                return xcrun(*simctl, "create", "SweetPad resource tools", model, runtime)
    raise SystemExit("The selected Xcode needs an iPhone simulator with iOS 17 or later")


def rendition_manifest(bundle):
    rows = json.loads(xcrun("assetutil", "--info", bundle / "Assets.car"))
    fields = ["Name", "AssetType", "RenditionName", "Idiom", "Scale", "Appearance",
              "SizeClass Horizontal", "SizeClass Vertical", "LayoutDirection", "Flippable", "PixelWidth", "PixelHeight"]
    # Xcode can pack the same public renditions into internal texture atlases.
    return sorted(tuple(row.get(key, "") for key in fields)
                  for row in rows if row.get("AssetType") in {"Image", "Vector"})


def compare_slots(linux, native, linux_plist, names, reader, *, icons_only=False):
    fields = ["Name", "AssetType", "Idiom", "Appearance", "Scale", "RenditionName", "PixelWidth", "PixelHeight",
              "Icon Index", "Sizes", "Colorspace", "ColorModel", "Encoding", "Color components", "Opaque"]
    def renditions(bundle):
        rows = json.loads(xcrun("assetutil", "--info", bundle / "Assets.car"))
        return sorted(json.dumps({k: r[k] for k in fields if k in r}, sort_keys=True)
                      for r in rows if "AssetType" in r and (not icons_only or r.get("Name") in names))

    expected, actual = renditions(native), renditions(linux)
    if not expected or actual != expected:
        raise SystemExit(f"Different asset slots in {linux.name}\nOnly in Xcode: {set(expected) - set(actual)}"
                         f"\nOnly in Linux: {set(actual) - set(expected)}")
    if plistlib.loads(linux_plist.read_bytes()) != plistlib.loads((native / "IconInfo.plist").read_bytes()):
        raise SystemExit(f"Different app icon Info.plist entries for {names}")
    for name in names:
        def icon_pixels(bundle):
            return subprocess.check_output([reader, bundle / "Assets.car", name], text=True).splitlines()
        native_pixels, linux_pixels = icon_pixels(native), icon_pixels(linux)
        if linux_pixels != native_pixels or len(native_pixels) != 6:
            raise SystemExit(f"Different {name} pixels (iPhone/iPad × default/dark/tinted):"
                             f"\nXcode {native_pixels}\nLinux {linux_pixels}")
        if name == "MapIcon":
            swatches = [(230, 30, 70, 255), (15, 45, 200, 255), (180, 180, 180, 255)]
            hashes = [hashlib.sha256(bytes(rgba) * 1024**2).hexdigest() for rgba in swatches]
            if [row.split()[-1] for row in native_pixels] != hashes * 2:
                raise SystemExit("MapIcon did not resolve the authored swatch for every appearance and device")
    print(f"Matched {len(expected)} asset slots and all six icon lookups for {', '.join(names)}", flush=True)


def check_design_markers(native):
    with tempfile.TemporaryDirectory() as tmp:
        for name, key in [("CoMapsCells", "canvasLocation"), ("CoMapsControls", "simulatedStatusBarMetrics")]:
            source = FIXTURES / "ibtool/runtime/comaps" / (name + ".xib")
            document = ET.parse(source)
            parent, child = next((p, c) for p in document.iter() for c in p if c.get("key") == key)
            parent.remove(child)
            control = Path(tmp) / source.name
            document.write(control, encoding="utf-8", xml_declaration=True)
            output = control.with_suffix(".nib")
            xcrun("ibtool", "--module", "App", *IOS_TARGET, "--compile", output, control)
            if output.read_bytes() != (native / output.name).read_bytes():
                raise SystemExit(f"Removing the design-time {key} changed Xcode's {name} nib")


def compare_symbol_catalog(linux, native_rows, catalog, count):
    def glyphs(rows):
        fields = ["Idiom", "Scale", "Reference Point Size", "Template Version", "Interpolatable", "Glyph RenderingMode",
                  "Contains Hierarchical Layers", "Contains Multicolor Layers"]
        return {(row["Name"], row["Glyph Weight"], row["Glyph Size"]): tuple(row.get(key) for key in fields)
                for row in rows if row.get("AssetType") == "Vector Glyph"}

    expected = glyphs(native_rows)
    actual = glyphs(json.loads(xcrun("assetutil", "--info", linux / "Assets.car")))
    sets = sorted(catalog.rglob("*.symbolset"))
    names = sorted(path.stem for path in sets)
    if len(sets) != count or any({key[0] for key in compiled} != set(names) for compiled in (expected, actual)):
        raise SystemExit(f"Expected {count} symbols in both catalogs for {catalog}")
    # Xcode versions can also materialize interpolated masters and cache different point sizes.
    # Compare the authored masters here. The full CoMaps probe also exercises all 27 weights and sizes in UIKit.
    sizes = {"S": "Small", "M": "Medium", "L": "Large"}
    authored = set()
    for path in sets:
        slot, = json.loads((path / "Contents.json").read_text())["symbols"]
        masters = ET.parse(path / slot["filename"]).find('.//{*}g[@id="Symbols"]')
        if masters is None or not len(masters):
            raise SystemExit(f"No symbol masters in {path}")
        for master in masters.findall("{*}g"):
            if len(master):
                weight, size = master.attrib["id"].rsplit("-", 1)
                authored.add((path.stem, weight, sizes[size]))
    for key in sorted(authored):
        if key not in expected or key not in actual or expected[key] != actual[key]:
            raise SystemExit(f"Symbol master {key} differs in {catalog}: Xcode {expected.get(key)}, Linux {actual.get(key)}")
    print(f"{catalog.name}: matched {len(authored)} authored masters. Additional interpolated masters: "
          f"Xcode {len(expected.keys() - authored)}, Linux {len(actual.keys() - authored)}.", flush=True)
    cache_keys = sorted({(row["Name"], row["Glyph Weight"], row["Glyph Size"], row["Scale"])
                         for row in native_rows if row.get("AssetType") == "Image" and "Glyph Cached Index" in row})
    variant_fields = ("name", "weight", "size")
    return {"names": names,
            "generated": [dict(zip(variant_fields, key)) for key in sorted(expected.keys() - actual.keys())],
            "cached": [dict(zip((*variant_fields, "display"), key)) for key in cache_keys]}


def compile_comaps_reference(resources, app, reference_output, icon_reader):
    shutil.unpack_archive(resources / "CoMapsImages.zip", app.parent)
    catalog = app.parent / "Images.xcassets"
    bundle = app / "XcodeCoMaps.bundle"
    bundle.mkdir()
    write_bundle_info(bundle)
    xcrun("actool", catalog, "--platform", "iphonesimulator", "--target-device", "iphone",
          "--target-device", "ipad", "--minimum-deployment-target", "15.6", "--bundle-identifier", COMAPS_BUNDLE_ID,
          *COMAPS_ICONS, "--output-partial-info-plist", bundle / "IconInfo.plist", "--compile", bundle)
    rows = json.loads(xcrun("assetutil", "--info", bundle / "Assets.car"))
    compare_slots(app, bundle, resources / "CoMapsIconInfo.plist", ["Icon", "Debug Icon"], icon_reader, icons_only=True)
    appearances = {
        "images": sorted({r["Name"] for r in rows if r.get("AssetType") == "Vector" and
                          r.get("Appearance") == "UIAppearanceDark" and r["RenditionName"].lower().endswith(".svg")}),
        "colors": sorted({r["Name"] for r in rows if r.get("AssetType") == "Color"}),
    }
    if len(appearances["images"]) != 24 or len(appearances["colors"]) != 19:
        raise SystemExit(f"Unexpected CoMaps appearance resources: {appearances}")
    (app / "CoMapsAppearances.json").write_text(json.dumps(appearances))
    names = sorted({r["Name"] for r in rows if r.get("AssetType") == "Vector"
                    and r.get("RenditionName", "").lower().endswith(".pdf")})
    sets = {pdf.parent for pdf in catalog.rglob("*.pdf")}
    if len(names) != len(sets) or not {"ic_booking_plus", "ic_booking_minus"}.issubset(names):
        raise SystemExit(f"Expected all {len(sets)} CoMaps PDF sets including both booking controls, got {names}")
    (app / "CoMapsPDFs.json").write_text(json.dumps(names))
    shutil.unpack_archive(resources / "CoMapsWidget.zip", app.parent)
    widget_catalog = app.parent / WIDGET
    native_widget = app / "XcodeWidget.bundle"
    linux_widget = app / "LinuxWidget.bundle"
    compile_image_bundle(native_widget, [widget_catalog])
    if reference_output:
        for native in [bundle, native_widget]:
            shutil.copyfile(native / "Assets.car", reference_output / (native.stem + ".car"))
    shutil.copytree(resources / linux_widget.name, linux_widget)
    widget_rows = json.loads(xcrun("assetutil", "--info", native_widget / "Assets.car"))
    app_symbols = compare_symbol_catalog(app, rows, catalog, 55)
    widget_symbols = compare_symbol_catalog(linux_widget, widget_rows, widget_catalog, 1)
    (app / "CoMapsSymbols.json").write_text(json.dumps({"app": app_symbols, "widget": widget_symbols}))


def prepare_fixtures(resources, app, icon_reader, reference_output):
    compile_fixtures(app, "Xcode")
    for kind in ["Variants", "PDFMasks", "Slots", "Symbols"]:
        linux, native = app / f"Linux{kind}.bundle", app / f"Xcode{kind}.bundle"
        shutil.copytree(resources / linux.name, linux)
        if reference_output:
            shutil.copyfile(native / "Assets.car", reference_output / f"{native.stem}.car")
        if kind in {"Variants", "PDFMasks"}:
            expected, actual = rendition_manifest(native), rendition_manifest(linux)
            if not expected or actual != expected:
                raise SystemExit(f"{kind} image renditions differ\\nXcode: {expected}\\nLinux: {actual}")
            print(f"{kind}: matched {len(expected)} Xcode image and vector renditions", flush=True)
    linux, native = app / "LinuxSlots.bundle", app / "XcodeSlots.bundle"
    compare_slots(linux, native, linux / "IconInfo.plist", ["MapIcon"], icon_reader)
    check_design_markers(native)
    native = app / "XcodeSymbols.bundle"
    rows = json.loads(xcrun("assetutil", "--info", native / "Assets.car"))
    compare_symbol_catalog(app / "LinuxSymbols.bundle", rows, CATALOGS / "LayeredSymbols.xcassets", 1)


def typecheck(target, sdk, symbols, calls):
    subprocess.run(["xcrun", "--sdk", "iphoneos", "swiftc", "-typecheck", "-sdk", sdk, "-target",
                    f"arm64-apple-ios{target}", symbols, calls], check=True)
    print(f"{calls.name} type-checks for iOS {target}", flush=True)


def run_probe(app, simctl, simulator, sdk, target, sources, comaps):
    bundle_id = f"dev.sweetpad.ResourceProbe.ios{target.replace('.', '-')}"
    flags = ["-D", "COMAPS"] if comaps else []
    subprocess.run(["xcrun", "--sdk", "iphonesimulator", "swiftc", "-parse-as-library", *flags, *sources,
                    "-sdk", sdk, "-target", f"{platform.machine()}-apple-ios{target}-simulator",
                    "-o", app / app.stem], check=True)
    with (app / "Info.plist").open("wb") as f:
        plistlib.dump({"CFBundleIdentifier": bundle_id, "CFBundleExecutable": app.stem, "CFBundleName": app.stem,
                       "CFBundlePackageType": "APPL", "CFBundleVersion": "1", "CFBundleShortVersionString": "1.0",
                       "CFBundleDevelopmentRegion": "en", "UIApplicationSceneManifest": {"UIApplicationSupportsMultipleScenes": False},
                       "CFBundleSupportedPlatforms": ["iPhoneSimulator"], "MinimumOSVersion": target}, f)
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
    subprocess.run(["xcrun", *simctl, "install", simulator, app], check=True, timeout=180)
    log = subprocess.run(["xcrun", *simctl, "launch", "--console-pty", "--terminate-running-process", simulator, bundle_id],
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=240)
    lines = log.stdout.splitlines()
    markers = ["Resource fixtures passed"]
    if comaps:
        markers.append("CoMaps corpus passed")
    if log.returncode or not all(marker in lines for marker in markers):
        raise SystemExit(f"iOS {target} resource probe failed\n{log.stdout}")
    for line in lines:
        if line.startswith("Compared ") or line in markers:
            print(line, flush=True)


def check(resources, simctl, simulator, reference_output, comaps):
    device_sdk = xcrun("--sdk", "iphoneos", "--show-sdk-path")
    sim_sdk = xcrun("--sdk", "iphonesimulator", "--show-sdk-path")
    if reference_output:
        reference_output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        app = Path(tmp) / "ResourceProbe.app"
        app.mkdir()
        icon_reader = app.parent / "icon-pixels"
        subprocess.run(["xcrun", "clang", "-fobjc-arc", "-framework", "Foundation", "-framework", "CoreGraphics",
                        HERE / "IconPixels.m", "-o", icon_reader], check=True)
        prepare_fixtures(resources, app, icon_reader, reference_output)
        probes = sorted(HERE.glob("*.swift"))
        for target in ["15.6", "17.0"]:
            typecheck(target, device_sdk, resources / f"FixtureSymbols-{target}.swift", FIXTURES / "actool/AssetCalls.swift")
        if not comaps:
            run_probe(app, simctl, simulator, sim_sdk, "15.6", probes, comaps=False)
            return
        for filename in ["TimeSelector.nib", "LinuxNavigation.nib", "Assets.car"]:
            shutil.copyfile(resources / filename, app / filename)
        compile_comaps_reference(resources, app, reference_output, icon_reader)
        xcrun("ibtool", "--module", "CoMaps", "--target-device", "iphone", "--minimum-deployment-target", "15.6",
              "--compile", app / "XcodeNavigation.nib", resources / NAVIGATION.name)
        for target in ["15.6", "17.0"]:
            symbols = resources / f"Symbols-{target}.swift"
            typecheck(target, device_sdk, symbols, COMAPS / "Images.swift")
            run_probe(app, simctl, simulator, sim_sdk, target, [*probes, *sorted(COMAPS.glob("*.swift")), symbols], comaps=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resources", type=Path, help="output of compile.py")
    parser.add_argument("--comaps", action="store_true", help="also run the corpus compiled with --comaps CHECKOUT")
    parser.add_argument("--simulator", help="reuse a simulator by UDID (otherwise create and delete a test iPhone)")
    parser.add_argument("--device-set", type=Path)
    parser.add_argument("--reference-output", type=Path, help="save the Xcode catalogs to reproduce a comparison")
    args = parser.parse_args()
    simctl = ["simctl", "--set", str(args.device_set.resolve())] if args.device_set else ["simctl"]
    simulator = args.simulator or create_iphone(simctl)
    try:
        subprocess.run(["xcrun", *simctl, "bootstatus", simulator, "-b"], check=True, timeout=600)
        check(args.resources.resolve(), simctl, simulator, args.reference_output, args.comaps)
    finally:
        if not args.simulator:
            subprocess.run(["xcrun", *simctl, "shutdown", simulator], check=False, timeout=60)
            subprocess.run(["xcrun", *simctl, "delete", simulator], check=True, timeout=60)
