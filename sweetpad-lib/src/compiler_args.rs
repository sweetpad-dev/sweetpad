//! Compiler argument generation: resolved build settings → the per-tool argv
//! `xcodebuild` would invoke. The layer directly above
//! [`crate::build_context::BuildContext::resolve`].
//!
//! Today this generates the `swiftc` module invocation. It emits the flags that
//! are a function of the resolved settings (module name, optimization, target
//! triple, search paths, active-compilation `-D`s, …) plus the build-system
//! defaults a current Xcode always passes (`-enable-batch-mode`,
//! `-explicit-module-build`, `-no-color-diagnostics`, …). It does **not** emit
//! the per-build output/intermediate geometry (`-o`, `-output-file-map`,
//! `-emit-module-path`, the module cache): those are validation-out-of-scope
//! (see the oracle comparator) and have no consumer here. The clang header
//! maps are the exception the editor forces — see [`header_map_paths`].
//!
//! Mappings are grounded against the captured oracle
//! (`fixtures/<slug>/.../compiler-args/`). Where a flag is a fixed build-system
//! default rather than a function of a setting, that is noted at the emit site.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::xcspec::{CliArgs, CompilerOption};

type Settings = BTreeMap<String, String>;

/// One generated tool invocation: the tool name, its argument vector, and the
/// input files it consumes (`.swift` for swiftc, the C-family sources for
/// clang; empty for the linker, which takes object files via geometry).
#[derive(Debug, Clone)]
pub struct ToolInvocation {
    pub tool: String,
    pub arguments: Vec<String>,
    pub input_files: Vec<String>,
}

/// The per-tool argv a target compiles + links with. A tool is `None` when the
/// target has no inputs for it (no `.swift` → no `swift`; no C-family source →
/// no `clang`; a non-linking product → no `link`).
#[derive(Debug, Clone)]
pub struct TargetCompilerArguments {
    pub target: String,
    pub swift: Option<ToolInvocation>,
    pub clang: Option<ToolInvocation>,
    pub link: Option<ToolInvocation>,
}

/// C-family source extensions a `clang`/`clang++` invocation compiles.
const CLANG_EXTS: &[&str] = &["c", "m", "mm", "cc", "cpp", "cxx", "C"];

/// The xcspec `FileTypes` language a C-family source extension belongs to. This
/// is the value Apple's options gate on (`CLANG_CXX_*` → `sourcecode.cpp.*`,
/// the ObjC warnings → `sourcecode.c.objc`/`sourcecode.cpp.objcpp`), so it lets
/// us emit only the flags a file's language actually accepts.
fn source_file_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "c" => "sourcecode.c.c",
        "m" => "sourcecode.c.objc",
        "mm" => "sourcecode.cpp.objcpp",
        "cc" | "cpp" | "cxx" | "C" => "sourcecode.cpp.cpp",
        _ => return None,
    })
}

/// The clang `-x <dialect>` token for an xcspec source `FileTypes` value.
fn dialect_for(file_type: &str) -> Option<&'static str> {
    Some(match file_type {
        "sourcecode.c.c" => "c",
        "sourcecode.c.objc" => "objective-c",
        "sourcecode.cpp.cpp" => "c++",
        "sourcecode.cpp.objcpp" => "objective-c++",
        _ => return None,
    })
}

/// The set of source `FileTypes` a list of C-family inputs covers — the
/// languages a target's clang invocation compiles. Used to gate
/// language-specific flags (a C++ `-std` never reaches an ObjC `.m`).
#[must_use]
pub fn clang_languages(paths: &[String]) -> BTreeSet<String> {
    paths
        .iter()
        .filter_map(|p| Path::new(p).extension().and_then(|e| e.to_str()))
        .filter_map(source_file_type)
        .map(String::from)
        .collect()
}

/// Assemble the full per-tool argv for one target from its resolved settings,
/// arch, product type, and source files. The entry point the bindings call.
///
/// The inputs are distinct resolved facts (settings, arch, product type, sources,
/// the swift/clang spec option sets, the toolchain version), so they stay
/// positional rather than bundled into a one-use struct.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn target_arguments(
    target: &str,
    settings: &Settings,
    arch: &str,
    product_type: Option<&str>,
    sources: &[PathBuf],
    frameworks: &[String],
    libraries: &[String],
    swift_options: &[CompilerOption],
    clang_options: &[CompilerOption],
    xcode_version: &str,
    has_package_products: bool,
    macro_plugins: &[PathBuf],
) -> TargetCompilerArguments {
    let mut swift_inputs = Vec::new();
    let mut clang_inputs = Vec::new();
    for src in sources {
        let path = src.to_string_lossy().into_owned();
        match src.extension().and_then(|e| e.to_str()) {
            Some("swift") => swift_inputs.push(path),
            Some(ext) if CLANG_EXTS.contains(&ext) => clang_inputs.push(path),
            _ => {}
        }
    }
    let swift = (!swift_inputs.is_empty()).then(|| ToolInvocation {
        tool: "swiftc".to_string(),
        arguments: swift_arguments(
            settings,
            arch,
            &swift_inputs,
            swift_options,
            xcode_version,
            has_package_products,
            macro_plugins,
        ),
        input_files: swift_inputs,
    });
    let clang_langs = clang_languages(&clang_inputs);
    let has_clang_sources = !clang_inputs.is_empty();
    let clang = has_clang_sources.then(|| ToolInvocation {
        tool: "clang".to_string(),
        arguments: clang_arguments(settings, arch, clang_options, &clang_langs),
        input_files: clang_inputs,
    });
    // A target links when it produces a binary from compiled sources. A
    // static library is assembled by libtool; everything else (framework, app,
    // tool, bundle, test, extension) links through the clang driver.
    let has_sources = swift.is_some() || clang.is_some();
    let tool = link_tool(settings, product_type);
    let link = (has_sources && links(product_type)).then(|| ToolInvocation {
        tool: tool.to_string(),
        arguments: if tool == "libtool" {
            static_lib_arguments(settings, arch)
        } else {
            link_arguments(settings, arch, frameworks, libraries, has_clang_sources)
        },
        input_files: Vec::new(),
    });
    TargetCompilerArguments {
        target: target.to_string(),
        swift,
        clang,
        link,
    }
}

/// Whether a product type links a binary. Nearly every type does — including
/// the loadable-bundle family: `com.apple.product-type.bundle` and the test
/// bundles (`bundle.unit-test`, `bundle.ui-testing`, …) all default to
/// `MACH_O_TYPE = mh_bundle` in `ProductTypes.xcspec` and link through the
/// clang driver. The exceptions carry no Mach-O at all: an aggregate / legacy
/// (external-build-tool) target runs scripts only, and In-App Purchase content
/// is a resource-only wrapper (`IsWrapper` with no `MACH_O_TYPE` in
/// `DarwinProductTypes.xcspec`). Unknown / absent product types are assumed to
/// link.
fn links(product_type: Option<&str>) -> bool {
    !matches!(
        product_type,
        Some("com.apple.product-type.aggregate" | "com.apple.product-type.in-app-purchase-content")
    )
}

/// `libtool` for a static library, the `clang` driver otherwise.
fn link_tool(settings: &Settings, product_type: Option<&str>) -> &'static str {
    let static_lib = product_type.is_some_and(|pt| pt.contains("library.static"))
        || settings.get("MACH_O_TYPE").map(String::as_str) == Some("staticlib");
    if static_lib { "libtool" } else { "clang" }
}

/// Build the `swiftc` module argv for one target+arch from its resolved
/// settings, routing the options the compiler xcspec cleanly encodes
/// (`options`) through that data and hand-coding the computed/build-system flags
/// it doesn't (the target triple, search paths, driver defaults, …). Pass `&[]`
/// for `options` to fall back to the hand-coded heuristic for every option.
/// `inputs` are the `.swift` files the invocation compiles, which decide
/// `-parse-as-library` ([`emit_parse_as_library`]).
///
/// Order is not significant — the oracle comparator scores argv as a multiset —
/// so flags are grouped by concern for readability.
#[must_use]
pub fn swift_arguments(
    settings: &Settings,
    arch: &str,
    inputs: &[String],
    options: &[CompilerOption],
    xcode_version: &str,
    has_package_products: bool,
    macro_plugins: &[PathBuf],
) -> Vec<String> {
    let mut a = ArgBuilder::default();
    let get = |k: &str| settings.get(k).map(String::as_str);
    let by_name: HashMap<&str, &CompilerOption> =
        options.iter().map(|o| (o.name.as_str(), o)).collect();
    // Spec-driven emit for one named option: its encoding applied to the
    // resolved value, or `None` when the spec lacks it / it didn't resolve.
    // An empty or still-unexpanded (`$(…)`) value emits nothing — it must not
    // fall through to an Enumeration's `<<otherwise>>` branch.
    let spec = |name: &str| -> Option<Vec<String>> {
        let opt = by_name.get(name)?;
        let value = settings.get(name)?;
        if value.is_empty() || value.contains("$(") {
            return None;
        }
        Some(emit_option(opt, value, settings))
    };

    // --- Identity + language -----------------------------------------------
    if let Some(module) = get("PRODUCT_MODULE_NAME").or_else(|| get("PRODUCT_NAME")) {
        a.pair("-module-name", module);
    }
    // SWIFT_OPTIMIZATION_LEVEL: the spec enum maps `-Owholemodule` specially and
    // passes everything else (`-Onone`/`-O`/`-Osize`) through as the flag itself.
    // The hand-coded fallbacks apply the same empty/unexpanded guard as
    // `spec`: a cleared `SWIFT_OPTIMIZATION_LEVEL =` xcconfig idiom would
    // otherwise emit a bare empty flag, and an empty `SWIFT_VERSION` an
    // invalid `-swift-version ""` swiftc rejects.
    let present = |v: &str| !v.is_empty() && !v.contains("$(");
    if let Some(args) = spec("SWIFT_OPTIMIZATION_LEVEL") {
        a.extend(args);
    } else if let Some(opt) = get("SWIFT_OPTIMIZATION_LEVEL").filter(|v| present(v)) {
        a.flag(opt);
    }
    // SWIFT_VERSION has no swift-spec encoding — the build system passes it,
    // collapsing `5.0` → `5`.
    if let Some(v) = get("SWIFT_VERSION").filter(|v| present(v)) {
        a.pair("-swift-version", swift_version(v));
    }
    emit_package_name(&mut a, settings);

    // --- Conditional compilation -------------------------------------------
    // SWIFT_ACTIVE_COMPILATION_CONDITIONS is a StringList encoded `-D$(value)`.
    if let Some(args) = spec("SWIFT_ACTIVE_COMPILATION_CONDITIONS") {
        a.extend(args);
    } else {
        for cond in ws(get("SWIFT_ACTIVE_COMPILATION_CONDITIONS")) {
            a.flag(&format!("-D{cond}"));
        }
    }
    emit_swift_spec_options(&mut a, settings, arch, options, &by_name);

    // --- Platform ----------------------------------------------------------
    if let Some(sdk) = get("SDKROOT") {
        a.pair("-sdk", sdk);
    }
    if let Some(triple) = target_triple(settings, arch) {
        a.pair("-target", &triple);
    }
    emit_resource_dirs(&mut a, settings);

    // --- Debugging + testing -----------------------------------------------
    if debug_info_enabled(get("DEBUG_INFORMATION_FORMAT")) {
        a.flag("-g");
        // Xcode serializes the debug options into the module for a debuggable build.
        a.pair("-Xfrontend", "-serialize-debugging-options");
    }
    if is_yes(get("ENABLE_TESTABILITY").unwrap_or("")) {
        a.flag("-enable-testing");
    }
    if is_yes(get("APPLICATION_EXTENSION_API_ONLY").unwrap_or("")) {
        a.flag("-application-extension");
    }

    // --- Search paths (structural; geometry-independent) -------------------
    if let Some(products) = get("BUILT_PRODUCTS_DIR") {
        a.pair("-I", products);
        // Swift-package products Xcode links dynamically build into a
        // `PackageFrameworks` subdir of the products dir (static products land
        // in the products dir itself, covered by `-I` above). Xcode emits this
        // `-F` only for targets that consume package products, so gate on it.
        if has_package_products {
            a.pair("-F", &format!("{products}/PackageFrameworks"));
        }
    }
    for p in ws_unquoted(get("SWIFT_INCLUDE_PATHS")) {
        a.pair("-I", &p);
    }
    for p in ws_unquoted(get("FRAMEWORK_SEARCH_PATHS")) {
        a.pair("-F", &p);
    }
    emit_unit_test_search_paths(&mut a, settings);
    emit_swift_system_search_paths(&mut a, settings);
    emit_parse_as_library(&mut a, settings, inputs);

    // Swift macros a package vends are out-of-process executable plugins. A
    // plugin *search path* doesn't discover executables, so the frontend
    // resolves a `#externalMacro(module:)` reference only when handed each
    // plugin explicitly — `-load-plugin-executable <exe>#<module>`, exactly as
    // Xcode emits it. The caller passes the plugins built into the host products
    // dir (empty unless the target consumes package products).
    for plugin in macro_plugins {
        if let Some(module) = plugin.file_name().and_then(|n| n.to_str()) {
            a.pair("-Xfrontend", "-load-plugin-executable");
            a.pair("-Xfrontend", &format!("{}#{module}", plugin.display()));
        }
    }

    // --- Clang importer flags ----------------------------------------------
    // GCC_PREPROCESSOR_DEFINITIONS reach the embedded clang importer as -Xcc -D.
    // Quote-aware: `APP_NAME='My App'` is one define — a plain whitespace
    // split would tear it into two garbage macros with unbalanced quotes.
    for def in ws_quoted(get("GCC_PREPROCESSOR_DEFINITIONS")) {
        a.pair("-Xcc", &format!("-D{def}"));
    }
    // The products `include` dir, where Xcode drops generated module maps.
    if let Some(products) = get("BUILT_PRODUCTS_DIR") {
        a.pair("-Xcc", &format!("-I{products}/include"));
    }

    // --- Module / header emission ------------------------------------------
    a.flag("-emit-module");
    a.flag("-emit-dependencies");
    // swiftc always emits the generated ObjC interface header into the build dir;
    // SWIFT_INSTALL_OBJC_HEADER only controls whether it is *installed* publicly.
    a.flag("-emit-objc-header");
    // SWIFT_OBJC_BRIDGING_HEADER imports a target's ObjC declarations into Swift;
    // the build system passes it as `-import-objc-header <path>` (the Swift
    // xcspec carries the setting but not the flag mapping), resolved against
    // SRCROOT when the project gives it relative.
    if let Some(header) = get("SWIFT_OBJC_BRIDGING_HEADER").filter(|h| !h.is_empty()) {
        let path = match get("SRCROOT") {
            Some(root) if !Path::new(header).is_absolute() => format!("{root}/{header}"),
            _ => header.to_string(),
        };
        a.pair("-import-objc-header", &path);
    }

    // --- User passthrough --------------------------------------------------
    // Quote-aware: CocoaPods quotes flag arguments (`-fmodule-map-file="…"`),
    // and a literal `"` in the token would hide the module map from swiftc.
    for f in ws_unquoted(get("OTHER_SWIFT_FLAGS")) {
        a.flag(&f);
    }

    // --- Compilation mode + build-system defaults --------------------------
    emit_compilation_defaults(&mut a, settings, xcode_major(xcode_version));

    a.into_vec()
}

/// Swift-spec options [`emit_swift_spec_options`] leaves alone. The first group
/// reaches the argv through code of its own in [`swift_arguments`]; the second
/// names the build's outputs, caches, path remapping and source migration, which
/// say nothing about how a file compiles.
const SWIFT_OPTIONS_SKIPPED: &[&str] = &[
    "CLANG_RESOURCE_DIR",
    "FRAMEWORK_SEARCH_PATHS",
    "GCC_GENERATE_DEBUGGING_SYMBOLS",
    "OTHER_SWIFT_FLAGS",
    "SDKROOT",
    "SWIFT_ACTIVE_COMPILATION_CONDITIONS",
    "SWIFT_CLANG_CXX_STANDARD_LIBRARY_HARDENING",
    "SWIFT_COMPILATION_MODE",
    "SWIFT_DEBUG_INFORMATION_FORMAT",
    "SWIFT_ENABLE_APP_EXTENSION",
    "SWIFT_ENABLE_BARE_SLASH_REGEX",
    "SWIFT_ENABLE_TESTABILITY",
    "SWIFT_ENFORCE_EXCLUSIVE_ACCESS",
    "SWIFT_LIBRARIES_ONLY",
    "SWIFT_MODULE_NAME",
    "SWIFT_OPTIMIZATION_LEVEL",
    "SWIFT_RESOURCE_DIR",
    "SWIFT_SERIALIZE_DEBUGGING_OPTIONS",
    "SWIFT_TARGET_TRIPLE",
    "SWIFT_WHOLE_MODULE_OPTIMIZATION",
    "SYSTEM_FRAMEWORK_SEARCH_PATHS",
    "__SWIFT_ENFORCE_EXCLUSIVE_ACCESS_DEBUG_ENFORCEMENT_DEBUG",
    "__SWIFT_ENFORCE_EXCLUSIVE_ACCESS_DEBUG_ENFORCEMENT_RELEASE",
    // Outputs, caches, path remapping and source migration.
    "CLANG_MODULE_CACHE_PATH",
    "SWIFT_ENABLE_PREFIX_MAPPING",
    "SWIFT_ENABLE_PROJECT_PREFIX_MAPPING",
    "SWIFT_INDEX_STORE_COMPRESS",
    "SWIFT_INDEX_STORE_ENABLE",
    "SWIFT_INDEX_STORE_ONLY_PROJECT_FILES",
    "SWIFT_MIGRATE_CODE",
    "SWIFT_OTHER_PREFIX_MAPPINGS",
    "SWIFT_OVERLOAD_PREBUILT_MODULE_CACHE_PATH",
    "SWIFT_RESPONSE_FILE_PATH",
];

/// Emit every other option the Swift xcspec encodes, as [`clang_arguments`]
/// does for the Clang one. Going by the spec rather than a list of names is
/// what carries a setting a new Xcode introduces: `SWIFT_DEFAULT_ACTOR_ISOLATION`
/// (`MainActor` → `-default-isolation=MainActor`) arrived with Xcode 26 app
/// templates, and an editor that misses it reports data races the build
/// doesn't have.
fn emit_swift_spec_options(
    a: &mut ArgBuilder,
    settings: &Settings,
    arch: &str,
    options: &[CompilerOption],
    by_name: &SpecIndex,
) {
    // Conditions ask for the language mode by the name the build system
    // computes it under. Swift 6 mode includes `StrictConcurrency` and the
    // older upcoming features, so Xcode stops passing them there.
    let mut settings = settings.clone();
    if let Some(version) = settings.get("SWIFT_VERSION").map(|v| swift_version(v)) {
        let version = version.to_string();
        settings.insert("EFFECTIVE_SWIFT_VERSION".into(), version);
    }
    let settings = &settings;
    emit_feature_flags(a, settings, by_name);
    for opt in options {
        // [`emit_feature_flags`] covers the per-feature settings.
        if opt.name.starts_with("SWIFT_UPCOMING_FEATURE_")
            || opt.name.starts_with("SWIFT_EXPERIMENTAL_FEATURE_")
            || SWIFT_OPTIONS_SKIPPED.contains(&opt.name.as_str())
        {
            continue;
        }
        let Some(value) = settings
            .get(&opt.name)
            .filter(|v| !v.is_empty() && !v.contains("$("))
        else {
            continue;
        };
        let arch_ok = opt.architectures.is_empty() || opt.architectures.iter().any(|a| a == arch);
        let cond_ok = opt
            .condition
            .as_ref()
            .is_none_or(|c| condition_holds(c, settings));
        if arch_ok && cond_ok {
            a.extend(emit_option(opt, value, settings));
        }
    }
}

/// A unit-test target compiles against the framework-under-test (the products
/// dir) and the platform's test frameworks: XCTest's ObjC API via `-F`, and its
/// Swift overlay — the `XCTAssert*` functions in `Developer/usr/lib/
/// XCTest.swiftmodule` — via `-I`. Without the `-I`, `import XCTest` in a test
/// file resolves only the ObjC half and the assertion functions are out of scope.
fn emit_unit_test_search_paths(a: &mut ArgBuilder, settings: &Settings) {
    if !settings
        .get("PRODUCT_TYPE")
        .is_some_and(|p| p.contains("unit-test"))
    {
        return;
    }
    if let Some(products) = settings.get("BUILT_PRODUCTS_DIR") {
        a.pair("-F", products);
    }
    if let Some(platform) = settings.get("PLATFORM_DIR") {
        a.pair("-F", &format!("{platform}/Developer/Library/Frameworks"));
        a.pair("-I", &format!("{platform}/Developer/usr/lib"));
    }
}

/// `-parse-as-library` where Swift Build passes it (`SwiftCompilerSpec`): under
/// `SWIFT_LIBRARIES_ONLY` (the xcspec's encoding), and for a compile of a
/// single file not named `main.swift` unless `SWIFT_DISABLE_PARSE_AS_LIBRARY`
/// is set. Without it a lone file compiles as the module's `main.swift`, so an
/// app whose only file declares `@main` reports top-level code.
fn emit_parse_as_library(a: &mut ArgBuilder, settings: &Settings, inputs: &[String]) {
    let yes = |key: &str| is_yes(settings.get(key).map_or("", String::as_str));
    let lone_file = matches!(
        inputs,
        [only] if Path::new(only).file_name().is_none_or(|name| name != "main.swift")
    );
    if yes("SWIFT_LIBRARIES_ONLY") || (lone_file && !yes("SWIFT_DISABLE_PARSE_AS_LIBRARY")) {
        a.flag("-parse-as-library");
    }
}

/// The system search paths, the way Swift Build hands them to swiftc
/// (`SwiftCompilerSpec.searchPathArguments`). Each `SYSTEM_FRAMEWORK_SEARCH_PATHS`
/// entry not already searched as a framework path is `-Fsystem` for Mac
/// Catalyst's `System/iOSSupport` `Frameworks` and `SubFrameworks`, where its
/// UIKit and SwiftUI live, or for every path under
/// `SYSTEM_FRAMEWORK_SEARCH_PATHS_USE_FSYSTEM`, and `-F` otherwise. Each
/// `SYSTEM_HEADER_SEARCH_PATHS` entry reaches the clang importer as
/// `-isystem`, once (Catalyst's value repeats its iOSSupport `usr/include`).
/// The resource directories, set where a Swift SDK stands in for Xcode,
/// whose compiler finds its own: the host compiler's can't read Apple's SDKs.
fn emit_resource_dirs(a: &mut ArgBuilder, settings: &Settings) {
    let set = |k: &str| {
        settings
            .get(k)
            .filter(|v| !v.is_empty() && !v.contains("$("))
    };
    if let Some(dir) = set("SWIFT_RESOURCE_DIR") {
        a.pair("-resource-dir", dir);
    }
    if let Some(dir) = set("CLANG_RESOURCE_DIR") {
        a.pair("-Xcc", "-resource-dir");
        a.pair("-Xcc", dir);
    }
}

fn emit_swift_system_search_paths(a: &mut ArgBuilder, settings: &Settings) {
    let all_fsystem = is_yes(
        settings
            .get("SYSTEM_FRAMEWORK_SEARCH_PATHS_USE_FSYSTEM")
            .map_or("", String::as_str),
    );
    let mut searched: BTreeSet<String> = a
        .out
        .windows(2)
        .filter(|w| matches!(w[0].as_str(), "-F" | "-Fsystem"))
        .map(|w| w[1].clone())
        .collect();
    for path in ws_unquoted(
        settings
            .get("SYSTEM_FRAMEWORK_SEARCH_PATHS")
            .map(String::as_str),
    ) {
        if !searched.insert(path.clone()) {
            continue;
        }
        let ios_support = path.ends_with("System/iOSSupport/System/Library/Frameworks")
            || path.ends_with("System/iOSSupport/System/Library/SubFrameworks");
        a.pair(
            if ios_support || all_fsystem {
                "-Fsystem"
            } else {
                "-F"
            },
            &path,
        );
    }
    let mut headers = BTreeSet::new();
    for path in ws_unquoted(
        settings
            .get("SYSTEM_HEADER_SEARCH_PATHS")
            .map(String::as_str),
    ) {
        if headers.insert(path.clone()) {
            a.pair("-Xcc", "-isystem");
            a.pair("-Xcc", &path);
        }
    }
}

/// Major version from an Xcode version string (`26.5.0` → 26), or 0 if absent /
/// unparseable — callers treat 0 as the current (modern) toolchain.
fn xcode_major(version: &str) -> u32 {
    version
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// Emit the compilation-mode flags (incremental batch vs whole-module) and the
/// driver / clang-importer defaults a current Xcode always passes to swiftc. A
/// few defaults turned over at the Xcode 26 explicit-modules cutover, so they are
/// gated on the toolchain major (an unknown version is treated as modern, since
/// the bindings always supply one).
fn emit_compilation_defaults(a: &mut ArgBuilder, settings: &Settings, major: u32) {
    let get = |k: &str| settings.get(k).map(String::as_str);
    let modern = major == 0 || major >= 26;
    a.flag("-c");
    // Debug builds compile incrementally in batches; a whole-module build
    // (explicit mode, or implied by -O/-Osize/-Owholemodule) compiles the module
    // at once and emits it in-process rather than separately.
    let mode_wmo =
        get("SWIFT_COMPILATION_MODE").is_some_and(|m| m.eq_ignore_ascii_case("wholemodule"));
    let opt_wmo =
        get("SWIFT_OPTIMIZATION_LEVEL").is_some_and(|o| o.eq_ignore_ascii_case("-Owholemodule"));
    let whole_module = mode_wmo
        || opt_wmo
        || get("SWIFT_OPTIMIZATION_LEVEL").is_some_and(|o| o == "-O" || o == "-Osize");
    if whole_module {
        // -Owholemodule already carries -whole-module-optimization via the
        // opt-level spec; an explicit compilation mode supplies it otherwise.
        if mode_wmo && !opt_wmo {
            a.flag("-whole-module-optimization");
        }
        a.flag("-no-emit-module-separately-wmo");
    } else {
        a.flag("-enable-batch-mode");
        a.flag("-incremental");
        a.flag("-disable-cmo");
    }
    // Pre-26 Swift drivers pass exclusivity enforcement explicitly; 26+ implies it.
    if !modern {
        a.flag("-enforce-exclusivity=checked");
    }
    // Defaults a current Xcode (16+/26) always passes to the Swift driver;
    // -experimental-emit-module-separately is incremental-only (a whole-module
    // build emits the module in-process, via -no-emit-module-separately-wmo).
    for flag in MODERN_DRIVER_DEFAULTS {
        if whole_module && *flag == "-experimental-emit-module-separately" {
            continue;
        }
        // SwiftPM turns bare-slash regex literals off for a package target
        // that does not opt in.
        if *flag == "-enable-bare-slash-regex" && get("SWIFT_ENABLE_BARE_SLASH_REGEX") == Some("NO")
        {
            continue;
        }
        a.flag(flag);
    }
    // C++ standard-library hardening: the 26 toolchain's libc++ injects this into
    // the clang importer for a Debug build (earlier toolchains don't).
    if modern && get("CONFIGURATION").is_some_and(|c| c.eq_ignore_ascii_case("Debug")) {
        a.pair(
            "-Xcc",
            "-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_DEBUG",
        );
    }
}

/// Build the `clang`/`clang++` per-target compile argv (the shared flag set, not
/// the per-file `-c <src>`/`-o <obj>` geometry) from resolved settings. The
/// warning/codegen flags are routed through the Clang xcspec's option encodings
/// (`options`, the `com.apple.compilers.llvm.clang.1_0` set); the platform flags
/// are computed.
///
/// `file_types` are the source languages the target compiles (see
/// [`clang_languages`]). An option is emitted only when its xcspec `FileTypes`
/// include one of them — so a C++ dialect/warning flag never lands on an ObjC
/// `.m`, and the ObjC warnings never land on a `.c`. A single-language target
/// also gets the leading `-x <dialect>` clang passes per file.
#[must_use]
pub fn clang_arguments(
    settings: &Settings,
    arch: &str,
    options: &[CompilerOption],
    file_types: &BTreeSet<String>,
) -> Vec<String> {
    let mut a = ArgBuilder::default();
    let get = |k: &str| settings.get(k).map(String::as_str);
    // A homogeneous target compiles every file as one dialect, which clang
    // selects with a leading `-x`; a mixed target sets `-x` per file (geometry).
    if file_types.len() == 1
        && let Some(dialect) = file_types.iter().next().and_then(|ft| dialect_for(ft))
    {
        a.pair("-x", dialect);
    }
    if let Some(triple) = target_triple(settings, arch) {
        a.pair("-target", &triple);
    }
    if let Some(sdk) = get("SDKROOT") {
        a.pair("-isysroot", sdk);
    }
    // Header/framework search paths live in the core build-settings spec, not the
    // Clang tool spec, so the option loop below never emits them — the editor's
    // front end needs them to find project headers and framework modules.
    emit_clang_search_paths(&mut a, settings, arch);
    // An option applies when its language, arch, and condition gates all pass. A
    // `FileTypes` is satisfied by a language the target compiles (or is empty, =
    // every C-family input; or `file_types` is empty = no info, gate nothing); an
    // `Architectures` is satisfied by the build arch (or is empty = every arch); a
    // `Condition` is the xcspec predicate evaluated against the settings (e.g.
    // `-fsanitize=integer` is gated on `$(CLANG_UNDEFINED_BEHAVIOR_SANITIZER)`, so
    // its sub-setting being `YES` doesn't emit the flag when the sanitizer is off).
    let applies = |opt: &CompilerOption| {
        let lang_ok = file_types.is_empty()
            || opt.file_types.is_empty()
            || opt.file_types.iter().any(|ft| file_types.contains(ft));
        let arch_ok = opt.architectures.is_empty() || opt.architectures.iter().any(|a| a == arch);
        let cond_ok = match &opt.condition {
            None => true,
            Some(c) => condition_holds(c, settings),
        };
        lang_ok && arch_ok && cond_ok
    };
    // Every applicable Clang-spec option whose value resolved (and isn't a
    // no-op default) contributes its encoded `-W…` / `-f…` flags.
    for opt in options {
        let Some(value) = settings.get(&opt.name) else {
            continue;
        };
        if value.is_empty() || value.contains("$(") || !applies(opt) {
            continue;
        }
        if opt.args.is_some() || opt.flag.is_some() || opt.prefix_flag.is_some() {
            let toks = emit_option(opt, value, settings);
            // The platform triple and sysroot are computed above; an option that
            // re-encodes them (CLANG_TARGET_TRIPLE_ARCHS → `-target`, the header
            // symlink dir → `-isysroot`) would duplicate them, often with an
            // unresolved `$(CURRENT_ARCH)`.
            if toks
                .first()
                .is_some_and(|t| t == "-target" || t == "-isysroot")
            {
                continue;
            }
            a.extend(toks);
        }
    }
    emit_custom_cflags(&mut a, settings, file_types);
    // The compile action every per-file clang runs (compile, don't link).
    a.flag("-c");
    a.into_vec()
}

/// Emit the free-form flag settings the build system appends after the xcspec
/// options, in Swift Build's `ClangCompilerSpec.standardFlags` order. The
/// Clang xcspec declares `OTHER_CFLAGS`, `OTHER_CPLUSPLUSFLAGS` and
/// `WARNING_CFLAGS` with no command-line encoding, so the option loop never
/// reaches them. Coming last, a user flag overrides the spec's
/// (`-fno-strict-aliasing` after `-fstrict-aliasing`), and its `-I` paths are
/// searched after `HEADER_SEARCH_PATHS`.
///
/// A C++ or ObjC++ compile takes `OTHER_CPLUSPLUSFLAGS` (which defaults to
/// `$(OTHER_CFLAGS)`), anything else `OTHER_CFLAGS`. A mixed set of languages
/// takes `OTHER_CFLAGS`, as Swift Build does for a file whose dialect it can't
/// name.
fn emit_custom_cflags(a: &mut ArgBuilder, settings: &Settings, file_types: &BTreeSet<String>) {
    let plus_plus = !file_types.is_empty()
        && file_types
            .iter()
            .all(|ft| matches!(ft.as_str(), "sourcecode.cpp.cpp" | "sourcecode.cpp.objcpp"));
    let other = if plus_plus {
        "OTHER_CPLUSPLUSFLAGS"
    } else {
        "OTHER_CFLAGS"
    };
    for key in [
        "PER_ARCH_CFLAGS",
        "WARNING_CFLAGS",
        "OPTIMIZATION_CFLAGS",
        "GLOBAL_CFLAGS",
        other,
        "PER_VARIANT_CFLAGS",
    ] {
        a.extend(ws_unquoted(settings.get(key).map(String::as_str)));
    }
}

/// Emit the clang header/framework search paths. The build system adds these
/// from the core build settings (not the Clang xcspec): the target's generated
/// header maps, the products dir's generated-headers `include` subdir +
/// `HEADER_SEARCH_PATHS` as `-I`, the target's generated-sources dirs, the
/// products dir + `FRAMEWORK_SEARCH_PATHS` as `-F`, the system framework paths
/// as `-iframework`, and the user/system header paths as `-iquote`/`-isystem`. Each `flag`/path pair is emitted once (a
/// setting often re-inherits the products dir), as `emit_library_paths` does
/// for `-L`.
fn emit_clang_search_paths(a: &mut ArgBuilder, settings: &Settings, arch: &str) {
    let get = |k: &str| settings.get(k).map(String::as_str);
    let products = get("BUILT_PRODUCTS_DIR");
    let mut paths: Vec<(&str, String)> = header_map_paths(settings);

    // `-I`: the products generated-headers dir, then HEADER_SEARCH_PATHS. (Bare
    // `BUILT_PRODUCTS_DIR` is a Swift-module path, not a clang header path.)
    if let Some(p) = products {
        paths.push(("-I", format!("{p}/include")));
    }
    paths.extend(
        ws_unquoted(get("HEADER_SEARCH_PATHS"))
            .into_iter()
            .map(|p| ("-I", p)),
    );

    // The target's generated sources: the `<Product>-Swift.h` an ObjC file in a
    // mixed target imports, the `_vers.c` stamp, Core Data / Intents classes.
    // Per-variant and per-arch first, then the flat dir, as the build system
    // orders them.
    if let Some(dir) = get("DERIVED_FILE_DIR") {
        let variant = get("CURRENT_VARIANT").unwrap_or("normal");
        for derived in [
            format!("{dir}-{variant}/{arch}"),
            format!("{dir}/{arch}"),
            dir.to_string(),
        ] {
            if Path::new(&derived).is_dir() {
                paths.push(("-I", derived));
            }
        }
    }

    // `-F`: the products dir, then FRAMEWORK_SEARCH_PATHS; then
    // SYSTEM_FRAMEWORK_SEARCH_PATHS as `-iframework`, less a path already
    // searched with `-F`, as Swift Build adds a system framework path.
    if let Some(p) = products {
        paths.push(("-F", p.to_string()));
    }
    paths.extend(
        ws_unquoted(get("FRAMEWORK_SEARCH_PATHS"))
            .into_iter()
            .map(|p| ("-F", p)),
    );
    let frameworks: BTreeSet<String> = paths
        .iter()
        .filter(|(flag, _)| *flag == "-F")
        .map(|(_, p)| p.clone())
        .collect();
    paths.extend(
        ws_unquoted(get("SYSTEM_FRAMEWORK_SEARCH_PATHS"))
            .into_iter()
            .filter(|p| !frameworks.contains(p))
            .map(|p| ("-iframework", p)),
    );
    paths.extend(
        ws_unquoted(get("USER_HEADER_SEARCH_PATHS"))
            .into_iter()
            .map(|p| ("-iquote", p)),
    );
    paths.extend(
        ws_unquoted(get("SYSTEM_HEADER_SEARCH_PATHS"))
            .into_iter()
            .map(|p| ("-isystem", p)),
    );

    let mut seen: BTreeSet<(&str, String)> = BTreeSet::new();
    for (flag, path) in paths {
        if seen.insert((flag, path.clone())) {
            a.pair(flag, &path);
        }
    }
}

/// The target's generated header maps, in the order the build system passes
/// them. A header map indexes every header a target can see by the spelling
/// that reaches it, which is what resolves `#import "Other.h"` for a header no
/// `HEADER_SEARCH_PATHS` entry names — a sibling directory's header, another
/// target's. Without them the editor reports `file not found`, and because a
/// failed `#import` is fatal to clang, every declaration below it becomes an
/// "undeclared identifier" too.
///
/// The basenames key off `PRODUCT_NAME` rather than the target name (a target
/// that renames its product gets maps named after the product). Only maps that
/// are on disk are named: a header map is written by the build, so pointing the
/// editor at one from a cold tree would say nothing a re-query after
/// `buildTarget/prepare` could act on.
fn header_map_paths(settings: &Settings) -> Vec<(&'static str, String)> {
    let get = |k: &str| settings.get(k).map(String::as_str);
    if get("USE_HEADERMAP") == Some("NO") {
        return Vec::new();
    }
    let (Some(dir), Some(product)) = (get("TEMP_DIR"), get("PRODUCT_NAME")) else {
        return Vec::new();
    };
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut push = |flag: &'static str, suffix: &str| {
        let path = format!("{dir}/{product}{suffix}");
        if Path::new(&path).is_file() {
            out.push((flag, path));
        }
    };
    push("-iquote", "-generated-files.hmap");
    push("-I", "-own-target-headers.hmap");
    // A build writes both cross-target maps but puts only one on the command
    // line: the framework-entry map where the frameworks are in the same
    // project, the other where a VFS overlay carries those entries instead. We
    // name both, since we emit no overlay (its path is a per-build hash) and
    // the framework-entry map is what recovers what the overlay would have
    // resolved. Naming the superset grants the editor nothing the build would
    // refuse: its extra entries are framework-style spellings for headers the
    // build installs.
    push("-I", "-all-non-framework-target-headers.hmap");
    push("-I", "-all-target-headers.hmap");
    if get("HEADERMAP_INCLUDES_PROJECT_HEADERS") != Some("NO") {
        push("-iquote", "-project-headers.hmap");
    }
    out
}

/// Emit one `-L` per unique library search path: the products dir (always —
/// the build system adds it to the link line itself, so it's present even on
/// Xcode versions whose `-showBuildSettings` view doesn't surface it in
/// LIBRARY_SEARCH_PATHS) plus LIBRARY_SEARCH_PATHS, de-duplicated like the
/// build system does. Returns the emitted paths so later additions (the
/// unit-test platform lib dir) can dedup against them.
fn emit_library_paths(a: &mut ArgBuilder, settings: &Settings) -> Vec<String> {
    let get = |k: &str| settings.get(k).map(String::as_str);
    let mut paths: Vec<String> = Vec::new();
    if let Some(products) = get("BUILT_PRODUCTS_DIR") {
        paths.push(products.to_string());
    }
    for p in ws_unquoted(get("LIBRARY_SEARCH_PATHS")) {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    for p in &paths {
        a.flag(&format!("-L{p}"));
    }
    paths
}

/// Build the link argv (`clang`-driver invoked) from resolved settings: the
/// platform triple, SDK, dylib/runpath/search-path flags, and version stamps.
/// The auto-linked framework imports, the `-add_ast_path` debug-info plumbing,
/// and the object filelist are out of scope (geometry / autolink), tracked by
/// the comparator tally rather than generated here.
#[must_use]
#[allow(clippy::too_many_lines)] // one cohesive link-line serializer, ordered to match xcodebuild
pub fn link_arguments(
    settings: &Settings,
    arch: &str,
    frameworks: &[String],
    libraries: &[String],
    has_clang_sources: bool,
) -> Vec<String> {
    let mut a = ArgBuilder::default();
    let get = |k: &str| settings.get(k).map(String::as_str);
    if let Some(triple) = target_triple(settings, arch) {
        a.pair("-target", &triple);
    }
    if let Some(sdk) = get("SDKROOT") {
        a.pair("-isysroot", sdk);
    }
    let mach_o = get("MACH_O_TYPE");
    if mach_o == Some("mh_dylib") {
        a.flag("-dynamiclib");
    }
    // A loadable bundle (a unit-test `.xctest`, a plug-in) links with -bundle.
    if mach_o == Some("mh_bundle") {
        a.flag("-bundle");
    }
    // A cleared `GCC_OPTIMIZATION_LEVEL =` must emit nothing — a bare `-O`
    // would silently link at clang's -O1 instead of the project's level.
    if let Some(level) =
        get("GCC_OPTIMIZATION_LEVEL").filter(|v| !v.is_empty() && !v.contains("$("))
    {
        a.flag(&format!("-O{level}"));
    }
    let library_paths = emit_library_paths(&mut a, settings);
    // `-F`: the products dir first (the build system puts it on the link line
    // itself, even on Xcode versions whose `-showBuildSettings` view doesn't
    // surface it in FRAMEWORK_SEARCH_PATHS), then the resolved search paths,
    // de-duplicated.
    let mut framework_paths: Vec<String> = Vec::new();
    if let Some(products) = get("BUILT_PRODUCTS_DIR") {
        framework_paths.push(products.to_string());
    }
    for p in ws_unquoted(get("FRAMEWORK_SEARCH_PATHS")) {
        if !framework_paths.contains(&p) {
            framework_paths.push(p);
        }
    }
    for p in &framework_paths {
        a.flag(&format!("-F{p}"));
    }
    // Swift-runtime stdlib search paths the driver adds for a Swift link.
    if let (Some(toolchain), Some(platform)) = (get("TOOLCHAIN_DIR"), get("PLATFORM_NAME")) {
        a.flag(&format!("-L{toolchain}/usr/lib/swift/{platform}"));
    }
    a.flag("-L/usr/lib/swift");
    // A unit-test bundle links XCTest from the platform test paths (its
    // products-dir `-F` is already first in the framework list above).
    if get("PRODUCT_TYPE").is_some_and(|p| p.contains("unit-test")) {
        let xcode_major = xcode_major_from_settings(settings);
        if let Some(platform) = get("PLATFORM_DIR") {
            let lib = format!("{platform}/Developer/usr/lib");
            if !library_paths.contains(&lib) {
                a.flag(&format!("-L{lib}"));
            }
            // The platform's bundled test frameworks also land on the header
            // include path of the link driver (every KingfisherTests capture
            // carries it on 15.4/16.4/26.5).
            a.pair(
                "-iframework",
                &format!("{platform}/Developer/Library/Frameworks"),
            );
        }
        // Xcode 26 marks XCTest as a hard dependency for the new linker
        // before the classic `-framework` reference.
        if xcode_major >= 26 {
            a.pair("-Xlinker", "-needed_framework");
            a.pair("-Xlinker", "XCTest");
        }
        a.pair("-framework", "XCTest");
        // The Swift XCTest shims arrived on the 16.x link line (plain
        // `-lXCTestSwiftSupport`); 26 adds the `-needed-l` marker too.
        if xcode_major >= 26 {
            a.flag("-Xlinker");
            a.flag("-needed-lXCTestSwiftSupport");
        }
        if xcode_major >= 16 {
            a.flag("-lXCTestSwiftSupport");
        }
    }
    // The Swift runtime rpath precedes the user runpaths: swift-build's
    // `computeRPaths` inserts `/usr/lib/swift` FIRST for a Swift link that
    // back-deploys — below the platform's Swift-Concurrency-in-the-OS floor
    // on Xcode 15/16 (macOS 12, iOS/tvOS 15, watchOS 8), and below the
    // aligned 26.0 on Xcode 26+ (the Swift `Span` back-deployment covers
    // every earlier deployment target; tuist's 26.5-targeting links are the
    // only corpus captures without it).
    let mut rpaths: Vec<String> = Vec::new();
    if get("SWIFT_VERSION").is_some_and(|v| !v.is_empty()) && swift_runtime_back_deploys(settings) {
        rpaths.push("/usr/lib/swift".to_string());
    }
    // xcodebuild de-duplicates the resolved runpath list (KingfisherTests'
    // authored chain repeats `@loader_path/../Frameworks`; the captures
    // carry it once).
    for p in ws_unquoted(get("LD_RUNPATH_SEARCH_PATHS")) {
        if !rpaths.contains(&p) {
            rpaths.push(p);
        }
    }
    for p in &rpaths {
        a.pair("-Xlinker", "-rpath");
        a.pair("-Xlinker", p);
    }
    if is_yes(get("APPLICATION_EXTENSION_API_ONLY").unwrap_or("")) {
        a.flag("-fapplication-extension");
    }
    // The dylib identity + version stamps only apply to a dylib link; an
    // executable or bundle never carries them.
    if mach_o == Some("mh_dylib") {
        if let Some(name) = get("LD_DYLIB_INSTALL_NAME") {
            a.pair("-install_name", name);
        }
        if let Some(v) = get("DYLIB_COMPATIBILITY_VERSION") {
            a.pair("-compatibility_version", v);
        }
        if let Some(v) = get("DYLIB_CURRENT_VERSION") {
            a.pair("-current_version", v);
        }
    }
    // Modern Xcode link-driver defaults, grounded across every captured macOS
    // link: a reproducible link, dead-code stripping (on unless disabled), and
    // the ObjC runtime (Swift uses ObjC interop on Apple platforms). A Debug
    // build also disables dedup for link speed.
    let xcode_major = xcode_major_from_settings(settings);
    a.pair("-Xlinker", "-reproducible");
    if get("DEAD_CODE_STRIPPING") != Some("NO") {
        // Ld.xcspec encodes the flag as a plain `-dead_strip`
        // (CommandLineFlag) through Xcode 16; 26 switched to the
        // `-Xlinker`-escaped pair.
        if xcode_major >= 26 {
            a.pair("-Xlinker", "-dead_strip");
        } else {
            a.flag("-dead_strip");
        }
    }
    if get("CONFIGURATION").is_some_and(|c| c.eq_ignore_ascii_case("Debug")) {
        a.pair("-Xlinker", "-no_deduplicate");
    }
    // Exported dynamic symbols follow the resolved LD_EXPORT_GLOBAL_SYMBOLS
    // (the build system flips it YES for unoptimized builds). Xcode 15's
    // Ld.xcspec spells it `-Xlinker -export_dynamic`; 16+ uses the clang
    // driver's `-rdynamic`.
    if get("LD_EXPORT_GLOBAL_SYMBOLS").is_some_and(is_yes) {
        if xcode_major >= 16 {
            a.flag("-rdynamic");
        } else {
            a.pair("-Xlinker", "-export_dynamic");
        }
    }
    // `LD_DEBUG_VARIANT` (Ld.xcspec, default YES) emits the marker whenever
    // any sanitizer or coverage mapping instruments the build.
    let instrumented = [
        "ENABLE_ADDRESS_SANITIZER",
        "ENABLE_THREAD_SANITIZER",
        "ENABLE_SANITIZER_COVERAGE",
        "ENABLE_UNDEFINED_BEHAVIOR_SANITIZER",
        "CLANG_COVERAGE_MAPPING",
    ]
    .iter()
    .any(|k| get(k).is_some_and(is_yes));
    if instrumented && get("LD_DEBUG_VARIANT") != Some("NO") {
        a.pair("-Xlinker", "-debug_variant");
    }
    // `LD_OBJC_ABI_VERSION` defaults to `$(OBJC_ABI_VERSION)` and emits the
    // pair whenever the setting resolves non-empty (the x86_64 simulator
    // SDKs carry `2`).
    let objc_abi = get("OBJC_ABI_VERSION")
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            // The x86_64 simulator SDKs pin the modern ObjC ABI explicitly
            // (alamofire's `Debug__iOS-sim` capture); the setting itself
            // doesn't surface through our resolution, so synthesize the
            // constant for that slice.
            (arch == "x86_64" && get("PLATFORM_NAME").is_some_and(|p| p.ends_with("simulator")))
                .then(|| "2".to_string())
        });
    if let Some(abi) = objc_abi {
        a.pair("-Xlinker", "-objc_abi_version");
        a.pair("-Xlinker", &abi);
    }
    // The link driver carries `-fobjc-arc` only when clang-compiled sources
    // participate in the link (KingfisherTests' ObjC test files); a
    // pure-Swift target keeps it off even with CLANG_ENABLE_OBJC_ARC=YES.
    if has_clang_sources && get("CLANG_ENABLE_OBJC_ARC").is_some_and(is_yes) {
        a.flag("-fobjc-arc");
    }
    a.flag("-fobjc-link-runtime");
    // A coverage-instrumented build links the profiling runtime.
    if get("CLANG_COVERAGE_MAPPING").is_some_and(is_yes) {
        a.flag("-fprofile-instr-generate");
    }
    // AST registration for the debugger: every captured Swift dynamic link
    // carries `-add_ast_path` for the product's own swiftmodule (the
    // intermediates `Objects-normal` copy — optimized builds included), plus
    // one entry per *linked Swift product* pointing at the dependency's
    // installed module (the demo app and test bundle register
    // `Kingfisher.framework/Modules/...`, the command-line tool registers the
    // linked dylib's `DynamicLib.swiftmodule/...` bundle in BUILT_PRODUCTS_DIR).
    if get("SWIFT_VERSION").is_some_and(|v| !v.is_empty())
        && let Some(module) = get("PRODUCT_MODULE_NAME").or_else(|| get("PRODUCT_NAME"))
        && let Some(obj_dir) = get("OBJECT_FILE_DIR_normal")
    {
        a.pair("-Xlinker", "-add_ast_path");
        a.pair(
            "-Xlinker",
            &format!("{obj_dir}/{arch}/{module}.swiftmodule"),
        );
    }
    // The dependency registrations arrived with Xcode 26's linker driver;
    // 15.4/16.4 captures carry only the own-module entry.
    if xcode_major >= 26
        && let (Some(products), Some(prefix)) = (
            get("BUILT_PRODUCTS_DIR"),
            get("SWIFT_PLATFORM_TARGET_PREFIX"),
        )
    {
        for fw in frameworks {
            a.pair("-Xlinker", "-add_ast_path");
            a.pair(
                "-Xlinker",
                &format!(
                    "{products}/{fw}.framework/Modules/{fw}.swiftmodule/{arch}-apple-{prefix}.swiftmodule"
                ),
            );
        }
        for lib in libraries {
            a.pair("-Xlinker", "-add_ast_path");
            a.pair(
                "-Xlinker",
                &format!("{products}/{lib}.swiftmodule/{arch}-apple-{prefix}.swiftmodule"),
            );
        }
    }
    // Frameworks the target links explicitly (its Frameworks build phase); the
    // ones the sources autolink via `import` are encoded in the objects, not here.
    for fw in frameworks {
        a.pair("-framework", fw);
    }
    for lib in libraries {
        a.flag(&format!("-l{lib}"));
    }
    // Quote-aware, like OTHER_SWIFT_FLAGS: xcconfigs quote linker arguments
    // (`-force_load "$(PODS_ROOT)/…/lib.a"`), and the quotes must not survive
    // into argv tokens.
    for f in ws_unquoted(get("OTHER_LDFLAGS")) {
        a.flag(&f);
    }
    a.into_vec()
}

/// The `libtool -static` argv for a static-library link. Far smaller than the
/// clang-driver link — the archive carries no triple, runpaths, or dylib flags,
/// just the arch, the deterministic-mode `-D`, the SDK (`-syslibroot`), and the
/// library search paths. The object filelist and `-o` / `-dependency_info` are
/// geometry, scored out by the comparator.
#[must_use]
pub fn static_lib_arguments(settings: &Settings, arch: &str) -> Vec<String> {
    let mut a = ArgBuilder::default();
    let get = |k: &str| settings.get(k).map(String::as_str);
    a.flag("-static");
    if !arch.is_empty() {
        a.pair("-arch_only", arch);
    }
    a.flag("-D");
    if let Some(sdk) = get("SDKROOT") {
        a.pair("-syslibroot", sdk);
    }
    emit_library_paths(&mut a, settings);
    a.into_vec()
}

/// The package a Swift package's target belongs to, which `package`
/// declarations are visible across. SwiftPM sets `SWIFT_PACKAGE_NAME` for
/// every package target; an Xcode project target sets none.
fn emit_package_name(a: &mut ArgBuilder, settings: &Settings) {
    if let Some(name) = settings
        .get("SWIFT_PACKAGE_NAME")
        .filter(|v| !v.is_empty() && !v.contains("$("))
    {
        a.pair("-package-name", name);
    }
}

/// Driver flags a current Xcode emits unconditionally for a Swift target. These
/// are build-system defaults, not functions of any user setting; they are
/// calibrated against the Xcode 26 oracle and revisited per-version in Phase 5.
const MODERN_DRIVER_DEFAULTS: &[&str] = &[
    "-enable-bare-slash-regex",
    "-no-color-diagnostics",
    "-use-frontend-parseable-output",
    "-save-temps",
    "-explicit-module-build",
    "-validate-clang-modules-once",
    "-emit-const-values",
    "-experimental-emit-module-separately",
];

// ----- helpers -------------------------------------------------------------

/// Ordered argv accumulator. A standalone flag is one token; a pair is two
/// (`-flag value`). Order isn't scored, but pairs must stay adjacent.
#[derive(Default)]
struct ArgBuilder {
    out: Vec<String>,
}

impl ArgBuilder {
    fn flag(&mut self, f: &str) {
        self.out.push(f.to_string());
    }
    fn pair(&mut self, flag: &str, value: &str) {
        self.out.push(flag.to_string());
        self.out.push(value.to_string());
    }
    fn extend(&mut self, items: Vec<String>) {
        self.out.extend(items);
    }
    fn into_vec(self) -> Vec<String> {
        self.out
    }
}

/// Emit the `-enable-upcoming-feature` / `-enable-experimental-feature` flags
/// for the resolved `SWIFT_UPCOMING_FEATURE_*` / `SWIFT_EXPERIMENTAL_FEATURE_*`
/// settings. The xcspec option (when present) carries the authoritative feature
/// name and the `YES`/`MIGRATE`/`NO` encoding; a setting the spec doesn't model
/// falls back to Title-casing its suffix.
fn emit_feature_flags(a: &mut ArgBuilder, settings: &Settings, by_name: &SpecIndex) {
    for (key, val) in settings {
        for (prefix, flag) in [
            ("SWIFT_UPCOMING_FEATURE_", "-enable-upcoming-feature"),
            (
                "SWIFT_EXPERIMENTAL_FEATURE_",
                "-enable-experimental-feature",
            ),
        ] {
            let Some(suffix) = key.strip_prefix(prefix) else {
                continue;
            };
            if let Some(opt) = by_name.get(key.as_str()) {
                if opt
                    .condition
                    .as_ref()
                    .is_none_or(|c| condition_holds(c, settings))
                {
                    a.extend(emit_option(opt, val, settings));
                }
            } else if is_yes(val) {
                a.pair(flag, &feature_name(suffix));
            }
        }
    }
}

type SpecIndex<'a> = HashMap<&'a str, &'a CompilerOption>;

/// Apply one option's xcspec command-line encoding to its resolved `value`.
fn emit_option(opt: &CompilerOption, value: &str, settings: &Settings) -> Vec<String> {
    if let Some(args) = &opt.args {
        return match args {
            CliArgs::ByValue { map, otherwise } => map
                .get(value)
                .or(otherwise.as_ref())
                .map(|tokens| {
                    tokens
                        .iter()
                        .map(|t| subst(t, value, settings))
                        // The spec spells "no flag" as `""` for some values.
                        .filter(|t| !t.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            CliArgs::List(tokens) => {
                let mut out = Vec::new();
                if opt.is_list {
                    for elem in value.split_whitespace() {
                        for t in tokens {
                            out.push(subst(t, elem, settings));
                        }
                    }
                } else {
                    for t in tokens {
                        out.push(subst(t, value, settings));
                    }
                }
                out
            }
        };
    }
    if let Some(flag) = &opt.flag {
        if value.eq_ignore_ascii_case("YES") {
            return vec![flag.clone()];
        }
        if value.is_empty() || value.eq_ignore_ascii_case("NO") {
            return Vec::new();
        }
        if opt.is_list {
            let mut out = Vec::new();
            for elem in value.split_whitespace() {
                out.push(flag.clone());
                out.push(elem.to_string());
            }
            return out;
        }
        return vec![flag.clone(), value.to_string()];
    }
    if let Some(prefix) = &opt.prefix_flag {
        return value
            .split_whitespace()
            .map(|elem| format!("{prefix}{elem}"))
            .collect();
    }
    Vec::new()
}

/// Substitute `$(value)` (and any `$(OTHER_SETTING)`) inside one xcspec arg
/// token, single-pass so a substituted value can't recurse.
fn subst(token: &str, value: &str, settings: &Settings) -> String {
    let mut out = String::with_capacity(token.len());
    let mut rest = token;
    while let Some(i) = rest.find("$(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find(')') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let var = &after[..j];
        if var == "value" {
            out.push_str(value);
        } else {
            out.push_str(settings.get(var).map_or("", String::as_str));
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    out
}

/// The Xcode major this resolution mirrors, from the resolved
/// `XCODE_VERSION_MAJOR` (`1540`/`1600`/`2600` → 15/16/26). `0` when absent.
fn xcode_major_from_settings(settings: &Settings) -> u32 {
    settings
        .get("XCODE_VERSION_MAJOR")
        .and_then(|v| v.parse::<u32>().ok())
        .map_or(0, |v| v / 100)
}

/// Whether a Swift link needs the leading `/usr/lib/swift` runtime rpath
/// (swift-build `computeRPaths`): the deployment target predates the
/// platform's Swift-Concurrency-in-the-OS floor (Xcode 15/16), or — on
/// Xcode 26+ — predates the aligned 26.0 the Swift `Span` back-deployment
/// covers.
fn swift_runtime_back_deploys(settings: &Settings) -> bool {
    let get = |k: &str| settings.get(k).map(String::as_str);
    let Some(dep) = get("DEPLOYMENT_TARGET_SETTING_NAME").and_then(get) else {
        return false;
    };
    let xcode_major = xcode_major_from_settings(settings);
    if xcode_major >= 26 {
        return version_lt(dep, "26.0");
    }
    let floor = match get("SWIFT_PLATFORM_TARGET_PREFIX") {
        Some("macos") => "12.0",
        Some("ios" | "tvos") => "15.0",
        Some("watchos") => "8.0",
        // visionOS shipped with Swift Concurrency in the OS from 1.0.
        _ => return false,
    };
    version_lt(dep, floor)
}

/// Numeric dotted-version comparison: `a < b`.
fn version_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split('.')
            .map(|c| c.trim().parse::<u64>().unwrap_or(0))
            .collect()
    };
    parse(a) < parse(b)
}

fn is_yes(v: &str) -> bool {
    v.eq_ignore_ascii_case("YES")
}

/// Whether an xcspec option's `Condition` predicate holds against the resolved
/// settings, deciding if the option contributes its argv. The grammar mirrors
/// Apple's macro-condition language: `$(VAR)` references, bare/quoted literals,
/// `==` / `!=` comparisons, `&&` / `||` / `!`, and parentheses. An undefined
/// `$(VAR)` is the empty string (Apple's semantics). Anything we cannot tokenize
/// or parse evaluates to `true`, so a malformed condition never silently drops a
/// real flag.
fn condition_holds(cond: &str, settings: &Settings) -> bool {
    let Some(toks) = tokenize_condition(cond) else {
        return true;
    };
    if toks.is_empty() {
        return true;
    }
    let mut p = CondParser {
        toks: &toks,
        pos: 0,
        depth: 0,
        settings,
    };
    match p.parse_or() {
        Some(v) if p.pos == toks.len() => v,
        _ => true,
    }
}

/// One lexeme of a `Condition` string.
#[derive(Debug, PartialEq, Eq)]
enum CondTok {
    LParen,
    RParen,
    Not,
    And,
    Or,
    Eq,
    Ne,
    /// `$(NAME)` — resolved against the settings when evaluated.
    Macro(String),
    /// A bare word or quoted string (`mh_object`, `'5'`, `""`), quotes stripped.
    Lit(String),
}

/// Lex a `Condition`. Returns `None` on a stray operator char so an
/// unrecognized condition falls back to always-applies rather than mis-parsing.
fn tokenize_condition(cond: &str) -> Option<Vec<CondTok>> {
    let bytes = cond.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            b'(' => {
                toks.push(CondTok::LParen);
                i += 1;
            }
            b')' => {
                toks.push(CondTok::RParen);
                i += 1;
            }
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                toks.push(CondTok::And);
                i += 2;
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                toks.push(CondTok::Or);
                i += 2;
            }
            b'=' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(CondTok::Eq);
                i += 2;
            }
            b'!' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(CondTok::Ne);
                i += 2;
            }
            b'!' => {
                toks.push(CondTok::Not);
                i += 1;
            }
            b'$' if bytes.get(i + 1) == Some(&b'(') => {
                let start = i + 2;
                let end = cond[start..].find(')')? + start;
                toks.push(CondTok::Macro(cond[start..end].to_string()));
                i = end + 1;
            }
            q @ (b'\'' | b'"') => {
                let start = i + 1;
                let end = bytes[start..].iter().position(|&b| b == q)? + start;
                toks.push(CondTok::Lit(cond[start..end].to_string()));
                i = end + 1;
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b' ' | b'\t'
                            | b'\n'
                            | b'\r'
                            | b'('
                            | b')'
                            | b'!'
                            | b'='
                            | b'&'
                            | b'|'
                            | b'\''
                            | b'"'
                            | b'$'
                    )
                {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                toks.push(CondTok::Lit(cond[start..i].to_string()));
            }
        }
    }
    Some(toks)
}

/// Recursive-descent evaluator over [`CondTok`]s. Precedence: `!` binds tighter
/// than `&&`, which binds tighter than `||`; comparisons sit between a pair of
/// terms. Both sides of `&&` / `||` are always evaluated (no short-circuit) so
/// the whole token stream is consumed and validated.
struct CondParser<'a> {
    toks: &'a [CondTok],
    pos: usize,
    depth: usize,
    settings: &'a Settings,
}

/// Recursion cap for [`CondParser`], matching the sibling parsers' guards
/// (`condition::MAX_DEPTH` et al.): a pathologically nested condition must
/// fall back to "applies" (the caller maps `None` to `true`) instead of
/// overflowing the stack.
const COND_MAX_DEPTH: usize = 64;

impl CondParser<'_> {
    fn parse_or(&mut self) -> Option<bool> {
        let mut v = self.parse_and()?;
        while matches!(self.toks.get(self.pos), Some(CondTok::Or)) {
            self.pos += 1;
            v = self.parse_and()? || v;
        }
        Some(v)
    }

    fn parse_and(&mut self) -> Option<bool> {
        let mut v = self.parse_unary()?;
        while matches!(self.toks.get(self.pos), Some(CondTok::And)) {
            self.pos += 1;
            v = self.parse_unary()? && v;
        }
        Some(v)
    }

    fn parse_unary(&mut self) -> Option<bool> {
        // `parse_or`/`parse_and` iterate; all recursion funnels through here
        // (`!` and `( … )`), so this is the one spot that needs the cap.
        if self.depth >= COND_MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let v = self.parse_unary_inner();
        self.depth -= 1;
        v
    }

    fn parse_unary_inner(&mut self) -> Option<bool> {
        let toks = self.toks;
        match toks.get(self.pos)? {
            CondTok::Not => {
                self.pos += 1;
                Some(!self.parse_unary()?)
            }
            CondTok::LParen => {
                self.pos += 1;
                let v = self.parse_or()?;
                if matches!(toks.get(self.pos), Some(CondTok::RParen)) {
                    self.pos += 1;
                    Some(v)
                } else {
                    None
                }
            }
            CondTok::Macro(_) | CondTok::Lit(_) => {
                let (lval, ltruthy) = self.take_term()?;
                match toks.get(self.pos) {
                    Some(CondTok::Eq) => {
                        self.pos += 1;
                        let (rval, _) = self.take_term()?;
                        Some(lval == rval)
                    }
                    Some(CondTok::Ne) => {
                        self.pos += 1;
                        let (rval, _) = self.take_term()?;
                        Some(lval != rval)
                    }
                    _ => Some(ltruthy),
                }
            }
            CondTok::RParen | CondTok::And | CondTok::Or | CondTok::Eq | CondTok::Ne => None,
        }
    }

    /// Consume a term, returning its resolved string value and truthiness (a
    /// `$(VAR)` resolves via the settings; a literal is its own text).
    fn take_term(&mut self) -> Option<(String, bool)> {
        let toks = self.toks;
        let settings = self.settings;
        let val = match toks.get(self.pos)? {
            CondTok::Macro(name) => settings.get(name).cloned().unwrap_or_default(),
            CondTok::Lit(s) => s.clone(),
            _ => return None,
        };
        self.pos += 1;
        let truthy = is_yes(&val);
        Some((val, truthy))
    }
}

/// Whitespace-split a setting value into non-empty tokens.
fn ws(v: Option<&str>) -> Vec<&str> {
    v.map(|s| s.split_whitespace().collect())
        .unwrap_or_default()
}

/// Split a setting value into the tokens the build system forms for argv:
/// whitespace-separated, but shell-like — a double- or single-quoted segment
/// (possibly starting mid-token, as in `-fmodule-map-file="…"`) keeps its
/// content including spaces, and the quote characters themselves are stripped.
/// Inside one kind of quote the other is literal.
///
/// xcconfigs quote both search paths and passthrough flags — CocoaPods writes
/// `FRAMEWORK_SEARCH_PATHS = $(inherited) "${PODS_CONFIGURATION_BUILD_DIR}/Pod"`
/// and `OTHER_SWIFT_FLAGS = $(inherited) -Xcc -fmodule-map-file="${PODS_…}/m.modulemap"` —
/// and if the quotes survive into an argv token, swiftc/clang read the quoted
/// string as a literal (relative) path and never find the framework / header /
/// module map. (Distinct from [`ws`], which leaves quotes intact for value
/// lists like preprocessor defines.)
/// Like [`ws_unquoted`], but the quote characters are *kept* in each token —
/// for value lists (preprocessor defines) where the quoting is part of the
/// value, yet a quoted segment's spaces still must not split the token:
/// `APP_NAME='My App'` is one define, not two.
fn ws_quoted(v: Option<&str>) -> Vec<String> {
    let Some(s) = v else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in s.chars() {
        match (ch, quote) {
            (c @ ('"' | '\''), None) => {
                quote = Some(c);
                cur.push(c);
                started = true;
            }
            (c, Some(q)) if c == q => {
                quote = None;
                cur.push(c);
            }
            (c, None) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (c, _) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

fn ws_unquoted(v: Option<&str>) -> Vec<String> {
    let Some(s) = v else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in s.chars() {
        match (ch, quote) {
            (c @ ('"' | '\''), None) => {
                quote = Some(c);
                started = true;
            }
            (c, Some(q)) if c == q => {
                quote = None;
            }
            (c, None) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (c, _) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out.retain(|t| !t.is_empty());
    out
}

/// `5.0` → `5`, `6.0` → `6`; anything else (e.g. `4.2`) is passed through.
fn swift_version(v: &str) -> &str {
    v.strip_suffix(".0").unwrap_or(v)
}

/// Debug info is on unless the format is empty / explicitly none.
fn debug_info_enabled(fmt: Option<&str>) -> bool {
    matches!(fmt, Some(f) if !f.is_empty() && !f.eq_ignore_ascii_case("none"))
}

/// `SWIFT_UPCOMING_FEATURE_EXISTENTIAL_ANY` → `ExistentialAny`: split the
/// screaming-snake suffix and Title-case each word. Exact for the common
/// features; the xcspec ingest (Phase 4) supplies the authoritative names where
/// this heuristic (acronyms, digits) would diverge.
fn feature_name(suffix: &str) -> String {
    suffix
        .split('_')
        .map(|word| {
            let mut c = word.chars();
            match c.next() {
                Some(first) => {
                    first.to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase()
                }
                None => String::new(),
            }
        })
        .collect()
}

/// The `swiftc -target` triple: `<arch>-<vendor>-<os><suffix>`. Prefers the
/// resolved `LLVM_TARGET_TRIPLE_OS_VERSION` (e.g. `macos10.12`); falls back to
/// composing `SWIFT_PLATFORM_TARGET_PREFIX` + the platform's deployment target.
fn target_triple(settings: &Settings, arch: &str) -> Option<String> {
    let get = |k: &str| settings.get(k).map(String::as_str);
    let vendor = get("LLVM_TARGET_TRIPLE_VENDOR").unwrap_or("apple");
    let suffix = get("LLVM_TARGET_TRIPLE_SUFFIX").unwrap_or("");
    let os = if let Some(os) = get("LLVM_TARGET_TRIPLE_OS_VERSION") {
        os.to_string()
    } else {
        let prefix = get("SWIFT_PLATFORM_TARGET_PREFIX")?;
        let dep_key = get("DEPLOYMENT_TARGET_SETTING_NAME")?;
        let dep = get(dep_key)?;
        format!("{prefix}{dep}")
    };
    if arch.is_empty() || os.is_empty() {
        return None;
    }
    Some(format!("{arch}-{vendor}-{os}{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TempDir;

    #[test]
    fn swift_version_strips_dot_zero() {
        assert_eq!(swift_version("5.0"), "5");
        assert_eq!(swift_version("6.0"), "6");
        assert_eq!(swift_version("4.2"), "4.2");
    }

    #[test]
    fn feature_name_title_cases() {
        assert_eq!(feature_name("EXISTENTIAL_ANY"), "ExistentialAny");
        assert_eq!(
            feature_name("FORWARD_TRAILING_CLOSURES"),
            "ForwardTrailingClosures"
        );
    }

    #[test]
    fn triple_prefers_resolved_os_version() {
        let mut s = Settings::new();
        s.insert("LLVM_TARGET_TRIPLE_OS_VERSION".into(), "macos10.12".into());
        assert_eq!(
            target_triple(&s, "arm64").as_deref(),
            Some("arm64-apple-macos10.12")
        );
    }

    #[test]
    fn triple_composes_from_prefix_and_deployment() {
        let mut s = Settings::new();
        s.insert("SWIFT_PLATFORM_TARGET_PREFIX".into(), "ios".into());
        s.insert(
            "DEPLOYMENT_TARGET_SETTING_NAME".into(),
            "IPHONEOS_DEPLOYMENT_TARGET".into(),
        );
        s.insert("IPHONEOS_DEPLOYMENT_TARGET".into(), "17.0".into());
        s.insert("LLVM_TARGET_TRIPLE_SUFFIX".into(), "-simulator".into());
        assert_eq!(
            target_triple(&s, "arm64").as_deref(),
            Some("arm64-apple-ios17.0-simulator")
        );
    }

    #[test]
    fn emits_core_semantic_flags() {
        let mut s = Settings::new();
        s.insert("PRODUCT_MODULE_NAME".into(), "Alamofire".into());
        s.insert("SWIFT_OPTIMIZATION_LEVEL".into(), "-Onone".into());
        s.insert("SWIFT_VERSION".into(), "5.0".into());
        s.insert("SWIFT_ACTIVE_COMPILATION_CONDITIONS".into(), "DEBUG".into());
        // No spec options: exercises the hand-coded fallback path.
        let args = swift_arguments(&s, "arm64", &[], &[], "26.5.0", false, &[]);
        let joined = args.join(" ");
        assert!(joined.contains("-module-name Alamofire"));
        assert!(joined.contains("-Onone"));
        assert!(joined.contains("-swift-version 5"));
        assert!(joined.contains("-DDEBUG"));
        assert!(args.contains(&"-c".to_string()));
    }

    #[test]
    fn spec_driven_optimization_and_conditions() {
        use crate::xcspec::CliArgs;
        let opt_level = CompilerOption {
            name: "SWIFT_OPTIMIZATION_LEVEL".into(),
            is_list: false,
            values: Vec::new(),
            flag: None,
            prefix_flag: None,
            args: Some(CliArgs::ByValue {
                map: BTreeMap::from([(
                    "-Owholemodule".into(),
                    vec!["-O".into(), "-whole-module-optimization".into()],
                )]),
                otherwise: Some(vec!["$(value)".into()]),
            }),
            file_types: vec![],
            architectures: vec![],
            condition: None,
        };
        let conds = CompilerOption {
            name: "SWIFT_ACTIVE_COMPILATION_CONDITIONS".into(),
            is_list: true,
            values: Vec::new(),
            flag: None,
            prefix_flag: None,
            args: Some(CliArgs::List(vec!["-D$(value)".into()])),
            file_types: vec![],
            architectures: vec![],
            condition: None,
        };
        let mut s = Settings::new();
        s.insert("SWIFT_OPTIMIZATION_LEVEL".into(), "-Owholemodule".into());
        s.insert(
            "SWIFT_ACTIVE_COMPILATION_CONDITIONS".into(),
            "DEBUG COCOAPODS".into(),
        );
        let args = swift_arguments(&s, "arm64", &[], &[opt_level, conds], "26.5.0", false, &[]);
        // The enum's special-cased `-Owholemodule` expands; conditions become -D.
        assert!(
            args.windows(2)
                .any(|w| w == ["-O", "-whole-module-optimization"])
        );
        assert!(args.contains(&"-DDEBUG".to_string()));
        assert!(args.contains(&"-DCOCOAPODS".to_string()));
    }

    #[test]
    fn condition_grammar() {
        let mut s = Settings::new();
        s.insert("ON".into(), "YES".into());
        s.insert("OFF".into(), "NO".into());
        s.insert("DRIVER".into(), "clang".into());
        s.insert("MACH".into(), "mh_execute".into());
        s.insert("PKG".into(), String::new());
        let h = |c: &str| condition_holds(c, &s);

        // Bare `$(VAR)` truthiness; an undefined macro is empty (false).
        assert!(h("$(ON)"));
        assert!(!h("$(OFF)"));
        assert!(!h("$(UNDEFINED)"));
        // Negation.
        assert!(h("!$(OFF)"));
        assert!(!h("! $(ON)"));
        // Comparisons against bare and quoted literals.
        assert!(h("$(DRIVER) == clang"));
        assert!(!h("$(DRIVER) == swiftc"));
        assert!(h("$(MACH) != mh_object"));
        assert!(h("$(PKG) == \"\""));
        assert!(h("$(UNDEFINED) == ''"));
        // Boolean composition and precedence (`&&` over `||`, parens override).
        assert!(h("$(ON) && $(DRIVER) == clang"));
        assert!(!h("$(ON) && $(OFF)"));
        assert!(h("$(OFF) || $(ON)"));
        assert!(h("$(OFF) || ($(ON) && $(DRIVER) == clang)"));
        assert!(!h("($(OFF) || $(UNDEFINED)) && $(ON)"));
        // The real UBSan gate and a constant-false literal.
        assert!(!h("$(CLANG_UNDEFINED_BEHAVIOR_SANITIZER)"));
        assert!(!h("NO"));
        // An unparseable condition falls back to applies (never drops a flag).
        assert!(h("$(ON) ^^ garbage"));
        assert!(h(""));
    }

    #[test]
    fn clang_skips_condition_failed_option() {
        use crate::xcspec::CliArgs;
        // `CLANG_UNDEFINED_BEHAVIOR_SANITIZER_INTEGER = YES` would emit
        // `-fsanitize=integer`, but the option is gated on the parent sanitizer.
        let ubsan_integer = CompilerOption {
            name: "CLANG_UNDEFINED_BEHAVIOR_SANITIZER_INTEGER".into(),
            is_list: false,
            values: Vec::new(),
            flag: None,
            prefix_flag: None,
            args: Some(CliArgs::ByValue {
                map: BTreeMap::from([("YES".into(), vec!["-fsanitize=integer".into()])]),
                otherwise: Some(vec![]),
            }),
            file_types: vec![],
            architectures: vec![],
            condition: Some("$(CLANG_UNDEFINED_BEHAVIOR_SANITIZER)".into()),
        };
        let langs = BTreeSet::from(["sourcecode.c.objc".to_string()]);

        let mut off = Settings::new();
        off.insert(
            "CLANG_UNDEFINED_BEHAVIOR_SANITIZER_INTEGER".into(),
            "YES".into(),
        );
        off.insert("CLANG_UNDEFINED_BEHAVIOR_SANITIZER".into(), "NO".into());
        let args = clang_arguments(&off, "arm64", std::slice::from_ref(&ubsan_integer), &langs);
        assert!(
            !args.contains(&"-fsanitize=integer".to_string()),
            "condition off must drop the flag: {args:?}"
        );

        // Turning the parent sanitizer on lets the same option through.
        let mut on = off.clone();
        on.insert("CLANG_UNDEFINED_BEHAVIOR_SANITIZER".into(), "YES".into());
        let args = clang_arguments(&on, "arm64", std::slice::from_ref(&ubsan_integer), &langs);
        assert!(args.contains(&"-fsanitize=integer".to_string()), "{args:?}");
    }

    #[test]
    fn macro_plugins_emit_load_plugin_executable() {
        // A package's executable macro plugin resolves only via the explicit
        // `-Xfrontend -load-plugin-executable -Xfrontend <plugin>#<module>` form.
        let s = Settings::new();
        let plugins = [PathBuf::from("/dd/Build/Products/Debug/MyMacros")];
        let args = swift_arguments(&s, "arm64", &[], &[], "26.5.0", false, &plugins);
        let joined = args.join(" ");
        assert!(
            args.iter().any(|a| a == "-load-plugin-executable"),
            "macro plugin not loaded: {args:?}"
        );
        assert!(
            joined.contains("/dd/Build/Products/Debug/MyMacros#MyMacros"),
            "plugin#module form missing: {joined}"
        );
    }

    #[test]
    fn package_products_emit_packageframeworks_search_path() {
        // Dynamic Swift-package products build into a `PackageFrameworks` subdir;
        // a target consuming package products needs that `-F` to import them.
        let mut s = Settings::new();
        s.insert(
            "BUILT_PRODUCTS_DIR".into(),
            "/dd/Build/Products/Debug".into(),
        );
        let args = swift_arguments(&s, "arm64", &[], &[], "26.5.0", true, &[]);
        assert!(
            args.windows(2)
                .any(|w| w[0] == "-F" && w[1] == "/dd/Build/Products/Debug/PackageFrameworks"),
            "no -F PackageFrameworks: {args:?}"
        );
    }

    #[test]
    fn ws_unquoted_splits_shell_like() {
        // Plain whitespace splitting, collapsing runs.
        assert_eq!(ws_unquoted(Some("-a  -b\t-c")), ["-a", "-b", "-c"]);
        assert_eq!(ws_unquoted(None), Vec::<String>::new());
        // A quoted segment keeps its spaces; the quotes themselves are stripped.
        assert_eq!(ws_unquoted(Some("\"/a dir/x\" /b")), ["/a dir/x", "/b"]);
        assert_eq!(ws_unquoted(Some("'/a dir/x'")), ["/a dir/x"]);
        // A quote opening mid-token glues onto the prefix (the CocoaPods form).
        assert_eq!(
            ws_unquoted(Some("-fmodule-map-file=\"/p dir/module.modulemap\"")),
            ["-fmodule-map-file=/p dir/module.modulemap"]
        );
        // Inside one kind of quote the other is literal.
        assert_eq!(ws_unquoted(Some("\"Bob's stuff\"")), ["Bob's stuff"]);
        assert_eq!(ws_unquoted(Some("'say \"hi\"'")), ["say \"hi\""]);
    }

    #[test]
    fn other_swift_flags_strip_cocoapods_quotes() {
        // CocoaPods quotes the module-map path in OTHER_SWIFT_FLAGS; a literal
        // `"` in the argv token would hide the module map from swiftc.
        let mut s = Settings::new();
        s.insert(
            "OTHER_SWIFT_FLAGS".into(),
            "$(inherited) -D COCOAPODS -Xcc \
             -fmodule-map-file=\"/dd/Build/Products/Debug-iphoneos/Pod A/Pod_A.modulemap\""
                .into(),
        );
        let args = swift_arguments(&s, "arm64", &[], &[], "26.5.0", false, &[]);
        assert!(
            args.contains(
                &"-fmodule-map-file=/dd/Build/Products/Debug-iphoneos/Pod A/Pod_A.modulemap"
                    .to_string()
            ),
            "quotes survived into the token: {args:?}"
        );
        assert!(args.contains(&"COCOAPODS".to_string()));
        assert!(!args.iter().any(|a| a.contains('"')), "{args:?}");
    }

    #[test]
    fn other_ldflags_strip_quotes() {
        let mut s = Settings::new();
        s.insert(
            "OTHER_LDFLAGS".into(),
            "-ObjC -force_load \"/pods root/Lib/libLib.a\"".into(),
        );
        let args = link_arguments(&s, "arm64", &[], &[], false);
        assert!(
            args.windows(2)
                .any(|w| w[0] == "-force_load" && w[1] == "/pods root/Lib/libLib.a"),
            "quotes survived into the token: {args:?}"
        );
        assert!(args.contains(&"-ObjC".to_string()));
    }

    #[test]
    fn links_classifies_product_types() {
        // The loadable-bundle family produces an mh_bundle and links: a generic
        // bundle (plug-in), a unit-test bundle, a UI-test bundle.
        assert!(links(Some("com.apple.product-type.bundle")));
        assert!(links(Some("com.apple.product-type.bundle.unit-test")));
        assert!(links(Some("com.apple.product-type.bundle.ui-testing")));
        assert!(links(Some("com.apple.product-type.application")));
        assert!(links(Some("com.apple.product-type.framework")));
        // Script-only / resource-only product types carry no Mach-O.
        assert!(!links(Some("com.apple.product-type.aggregate")));
        assert!(!links(Some(
            "com.apple.product-type.in-app-purchase-content"
        )));
        // Absent / unknown product types are assumed to link.
        assert!(links(None));
        assert!(links(Some("com.apple.product-type.future-unknown")));
    }

    /// A unique scratch dir standing in for a target's build tree — the header
    /// maps and generated-sources dirs are only emitted when they exist, so
    /// these tests have to put real files on disk.
    fn scratch(name: &str) -> TempDir {
        TempDir::new(&format!("sweetpad-hmap-{name}"))
    }

    /// The `(flag, value)` pairs in an argv, for asserting on search paths.
    fn pairs(args: &[String]) -> Vec<(String, String)> {
        args.windows(2)
            .map(|w| (w[0].clone(), w[1].clone()))
            .collect()
    }

    /// Settings for a target whose build tree is `temp`, with the four header
    /// maps optionally written out.
    fn hmap_settings(temp: &Path, product: &str, written: bool) -> Settings {
        if written {
            for suffix in [
                "-generated-files.hmap",
                "-own-target-headers.hmap",
                "-all-non-framework-target-headers.hmap",
                "-project-headers.hmap",
            ] {
                std::fs::write(temp.join(format!("{product}{suffix}")), "").expect("write hmap");
            }
        }
        let mut s = Settings::new();
        s.insert("TEMP_DIR".into(), temp.to_string_lossy().into_owned());
        s.insert("PRODUCT_NAME".into(), product.into());
        s.insert(
            "BUILT_PRODUCTS_DIR".into(),
            "/dd/Build/Products/Debug".into(),
        );
        s
    }

    #[test]
    fn header_maps_emit_once_the_build_has_written_them() {
        let temp = scratch("written");
        let s = hmap_settings(&temp, "Widget", true);
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let got = pairs(&a.into_vec());
        let t = temp.to_string_lossy();
        for (flag, suffix) in [
            ("-iquote", "-generated-files.hmap"),
            ("-I", "-own-target-headers.hmap"),
            ("-I", "-all-non-framework-target-headers.hmap"),
            ("-iquote", "-project-headers.hmap"),
        ] {
            let want = (flag.to_string(), format!("{t}/Widget{suffix}"));
            assert!(got.contains(&want), "missing {want:?} in {got:?}");
        }
    }

    #[test]
    fn header_maps_are_silent_before_the_build_writes_them() {
        let temp = scratch("cold");
        let s = hmap_settings(&temp, "Widget", false);
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let args = a.into_vec();
        assert!(
            !args.iter().any(|a| a.contains(".hmap")),
            "named a header map that is not on disk: {args:?}"
        );
    }

    #[test]
    fn header_map_basename_follows_the_product_not_the_target() {
        let temp = scratch("product");
        let mut s = hmap_settings(&temp, "DifferentProductName", true);
        s.insert("TARGET_NAME".into(), "Widget".into());
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let args = a.into_vec();
        assert!(
            args.iter()
                .any(|a| a.ends_with("/DifferentProductName-project-headers.hmap")),
            "keyed the header maps off the target name: {args:?}"
        );
    }

    #[test]
    fn header_map_gates_follow_xcodes() {
        let temp = scratch("gates");
        let mut off = hmap_settings(&temp, "Widget", true);
        off.insert("USE_HEADERMAP".into(), "NO".into());
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &off, "arm64");
        let args = a.into_vec();
        assert!(
            !args.iter().any(|a| a.contains(".hmap")),
            "USE_HEADERMAP = NO still emitted header maps: {args:?}"
        );

        let mut no_project = hmap_settings(&temp, "Widget", true);
        no_project.insert("HEADERMAP_INCLUDES_PROJECT_HEADERS".into(), "NO".into());
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &no_project, "arm64");
        let args = a.into_vec();
        assert!(
            args.iter().any(|a| a.ends_with("-own-target-headers.hmap")),
            "the other maps should survive the project-headers gate: {args:?}"
        );
        assert!(
            !args.iter().any(|a| a.ends_with("-project-headers.hmap")),
            "HEADERMAP_INCLUDES_PROJECT_HEADERS = NO still emitted it: {args:?}"
        );
    }

    #[test]
    fn both_cross_target_maps_are_named_when_the_build_wrote_them() {
        // Which of the two a build puts on the command line depends on whether a
        // VFS overlay is carrying the framework-style entries; we emit no
        // overlay, so we name both and let the one that is empty cost nothing.
        let temp = scratch("cross-target");
        let s = hmap_settings(&temp, "Widget", false);
        std::fs::write(temp.join("Widget-all-target-headers.hmap"), "").expect("write hmap");
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let args = a.into_vec();
        assert!(
            args.iter()
                .any(|a| a.ends_with("/Widget-all-target-headers.hmap"))
        );

        std::fs::write(
            temp.join("Widget-all-non-framework-target-headers.hmap"),
            "",
        )
        .expect("write hmap");
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let args = a.into_vec();
        for suffix in [
            "/Widget-all-non-framework-target-headers.hmap",
            "/Widget-all-target-headers.hmap",
        ] {
            assert!(
                args.iter().any(|a| a.ends_with(suffix)),
                "missing {suffix} in {args:?}"
            );
        }
    }

    #[test]
    fn generated_sources_dirs_are_emitted_when_they_exist() {
        // `<Product>-Swift.h` lands in one of these; which ones a build creates
        // depends on whether it generates per-arch sources at all.
        let temp = scratch("derived");
        let derived = temp.join("DerivedSources");
        std::fs::create_dir_all(derived.join("arm64")).expect("create derived dirs");
        std::fs::create_dir_all(temp.join("DerivedSources-normal/arm64"))
            .expect("create variant dir");
        let mut s = hmap_settings(&temp, "Widget", false);
        s.insert(
            "DERIVED_FILE_DIR".into(),
            derived.to_string_lossy().into_owned(),
        );
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let got = pairs(&a.into_vec());
        let d = derived.to_string_lossy();
        for want in [
            format!("{d}-normal/arm64"),
            format!("{d}/arm64"),
            d.to_string(),
        ] {
            assert!(
                got.contains(&("-I".to_string(), want.clone())),
                "missing -I {want} in {got:?}"
            );
        }

        // A tree with only the flat dir names only the flat dir.
        let _ = std::fs::remove_dir_all(derived.join("arm64"));
        let _ = std::fs::remove_dir_all(temp.join("DerivedSources-normal"));
        let mut a = ArgBuilder::default();
        emit_clang_search_paths(&mut a, &s, "arm64");
        let got = pairs(&a.into_vec());
        assert!(got.contains(&("-I".to_string(), d.to_string())));
        assert!(!got.contains(&("-I".to_string(), format!("{d}/arm64"))));
    }

    /// Mac Catalyst's UIKit and SwiftUI live under the macOS SDK's
    /// `System/iOSSupport`, which Swift Build passes swiftc as `-Fsystem` and
    /// `-Xcc -isystem`, once each though the setting repeats them. Any other
    /// system framework path is a plain `-F`, and none repeats a `-F` already
    /// there.
    #[test]
    fn swift_passes_system_search_paths_as_swift_build_does() {
        let sdk = "/SDKs/MacOSX.sdk";
        let frameworks = format!("{sdk}/System/iOSSupport/System/Library/Frameworks");
        let subframeworks = format!("{sdk}/System/iOSSupport/System/Library/SubFrameworks");
        let include = format!("{sdk}/System/iOSSupport/usr/include");
        let mut s = Settings::new();
        s.insert(
            "SYSTEM_FRAMEWORK_SEARCH_PATHS".into(),
            format!(" {frameworks} {subframeworks} /Vendor/Frameworks /Shared {frameworks}"),
        );
        s.insert("FRAMEWORK_SEARCH_PATHS".into(), "/Shared".into());
        s.insert(
            "SYSTEM_HEADER_SEARCH_PATHS".into(),
            format!(" {include}  {include}"),
        );
        let args = swift_arguments(&s, "arm64", &[], &[], "27.0.0", false, &[]);
        let found = pairs(&args);
        let count = |flag: &str, value: &str| {
            found
                .iter()
                .filter(|(f, v)| f == flag && v == value)
                .count()
        };
        assert_eq!(count("-Fsystem", &frameworks), 1, "{args:?}");
        assert_eq!(count("-Fsystem", &subframeworks), 1, "{args:?}");
        assert_eq!(count("-F", "/Vendor/Frameworks"), 1, "{args:?}");
        assert_eq!(count("-F", "/Shared"), 1, "{args:?}");
        assert_eq!(count("-Fsystem", "/Shared"), 0, "{args:?}");
        let isystem = args
            .windows(4)
            .filter(|w| w[..] == ["-Xcc", "-isystem", "-Xcc", include.as_str()])
            .count();
        assert_eq!(isystem, 1, "{args:?}");

        s.insert(
            "SYSTEM_FRAMEWORK_SEARCH_PATHS_USE_FSYSTEM".into(),
            "YES".into(),
        );
        let args = swift_arguments(&s, "arm64", &[], &[], "27.0.0", false, &[]);
        assert!(
            pairs(&args).contains(&("-Fsystem".to_string(), "/Vendor/Frameworks".to_string())),
            "{args:?}"
        );
    }

    /// Swift Build parses a lone file as a library unless it is `main.swift`
    /// or `SWIFT_DISABLE_PARSE_AS_LIBRARY` says not to, and parses every file
    /// as one under `SWIFT_LIBRARIES_ONLY`. A module of several files needs
    /// no flag: only its `main.swift` holds top-level code.
    #[test]
    fn parse_as_library_follows_swift_build() {
        let inputs =
            |names: &[&str]| -> Vec<String> { names.iter().map(|n| format!("/src/{n}")).collect() };
        let count = |settings: &[(&str, &str)], names: &[&str]| {
            let mut s = Settings::new();
            for (k, v) in settings {
                s.insert((*k).to_string(), (*v).to_string());
            }
            swift_arguments(&s, "arm64", &inputs(names), &[], "27.0.0", false, &[])
                .iter()
                .filter(|a| *a == "-parse-as-library")
                .count()
        };
        assert_eq!(count(&[], &["App.swift"]), 1);
        assert_eq!(count(&[], &["main.swift"]), 0);
        assert_eq!(count(&[], &["App.swift", "Model.swift"]), 0);
        assert_eq!(count(&[], &[]), 0);
        assert_eq!(
            count(&[("SWIFT_DISABLE_PARSE_AS_LIBRARY", "YES")], &["App.swift"]),
            0
        );
        assert_eq!(
            count(&[("SWIFT_LIBRARIES_ONLY", "YES")], &["A.swift", "B.swift"]),
            1
        );
        assert_eq!(count(&[("SWIFT_LIBRARIES_ONLY", "YES")], &["App.swift"]), 1);
    }

    /// clang searches each system framework path with `-iframework`, except
    /// one already searched with `-F`.
    #[test]
    fn clang_passes_system_frameworks_as_iframework() {
        let mut s = Settings::new();
        s.insert(
            "SYSTEM_FRAMEWORK_SEARCH_PATHS".into(),
            "/Platform/Developer/Library/Frameworks /Shared".into(),
        );
        s.insert("FRAMEWORK_SEARCH_PATHS".into(), "/Shared".into());
        let file_types = BTreeSet::from(["sourcecode.c.objc".to_string()]);
        let args = clang_arguments(&s, "arm64", &[], &file_types);
        let found = pairs(&args);
        assert!(
            found.contains(&(
                "-iframework".to_string(),
                "/Platform/Developer/Library/Frameworks".to_string()
            )),
            "{args:?}"
        );
        assert!(
            !found.contains(&("-iframework".to_string(), "/Shared".to_string())),
            "{args:?}"
        );
    }

    /// An ObjC compile takes `OTHER_CFLAGS` and a C++ one
    /// `OTHER_CPLUSPLUSFLAGS`, both after `WARNING_CFLAGS` and the spec's own
    /// flags, so a user flag overrides the spec's.
    #[test]
    fn clang_appends_custom_flags_by_language() {
        use crate::xcspec::CliArgs;
        let strict_aliasing = CompilerOption {
            name: "GCC_STRICT_ALIASING".into(),
            is_list: false,
            values: Vec::new(),
            flag: None,
            prefix_flag: None,
            args: Some(CliArgs::ByValue {
                map: BTreeMap::from([("YES".into(), vec!["-fstrict-aliasing".into()])]),
                otherwise: Some(vec![]),
            }),
            file_types: vec![],
            architectures: vec![],
            condition: None,
        };
        let mut s = Settings::new();
        s.insert("GCC_STRICT_ALIASING".into(), "YES".into());
        s.insert("WARNING_CFLAGS".into(), "-Wextra-semi".into());
        s.insert(
            "OTHER_CFLAGS".into(),
            "-DOTHER_C=1 \"-DSPACED=a b\" -fno-strict-aliasing".into(),
        );
        s.insert(
            "OTHER_CPLUSPLUSFLAGS".into(),
            "-DOTHER_C=1 -DOTHER_CXX=1".into(),
        );
        let opts = std::slice::from_ref(&strict_aliasing);
        let args_for = |file_types: &[&str]| {
            let langs = file_types.iter().map(|ft| (*ft).to_string()).collect();
            clang_arguments(&s, "arm64", opts, &langs)
        };
        // The last `n` arguments before the trailing `-c`.
        let tail = |args: &[String], n: usize| args[args.len() - 1 - n..args.len() - 1].to_vec();

        assert_eq!(
            tail(&args_for(&["sourcecode.c.objc"]), 5),
            [
                "-fstrict-aliasing",
                "-Wextra-semi",
                "-DOTHER_C=1",
                "-DSPACED=a b",
                "-fno-strict-aliasing"
            ],
        );
        assert_eq!(
            tail(&args_for(&["sourcecode.cpp.objcpp"]), 3),
            ["-Wextra-semi", "-DOTHER_C=1", "-DOTHER_CXX=1"]
        );

        // A target mixing C and C++ sources takes the C flags.
        let args = args_for(&["sourcecode.c.c", "sourcecode.cpp.cpp"]);
        assert!(
            args.contains(&"-fno-strict-aliasing".to_string()),
            "{args:?}"
        );
        assert!(!args.contains(&"-DOTHER_CXX=1".to_string()), "{args:?}");
    }
}
