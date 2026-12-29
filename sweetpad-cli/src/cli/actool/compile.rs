//! actool's `--compile`: what Swift Build links into the product for a
//! target's catalogs. The colors, images, symbols and app icons go in an
//! `Assets.car` (see [`super::car`]), with each PDF and SVG drawn at the
//! platform's scales (see [`super::vector`]) and each symbol template read
//! into its masters (see [`super::glyph`]). An iOS app icon also goes in as
//! the loose PNGs the home screen reads, and a macOS one as an `.icns` file
//! (see [`super::icns`]); a watchOS one is in the car alone. A warning names
//! what's still missing: images in other formats, colors for traits the
//! stand-in doesn't compile, and assets of other kinds.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::car::{
    Appearance, Bitmap, Car, ColorSpace, Family, Glyph, Part, Rendering, Source, Variant,
};
use super::catalog::{Asset, Catalog, Entry, Kind, SizeClasses, SymbolRendering, qualified_name};
use super::photo::Photo;
use super::uti;
use super::vector::{Drawing, Format};
use super::{Args, catalogs, glyph, icns, raster, target_devices, write};
use crate::cli::xml_plist;

#[allow(clippy::too_many_lines)] // one linear run: icons, the car, the report, the outputs
pub(super) fn compile(args: &Args) -> Result<(), String> {
    let output = PathBuf::from(
        args.value("--compile")
            .ok_or("--compile needs a directory")?,
    );
    std::fs::create_dir_all(&output)
        .map_err(|e| format!("couldn't create {}: {e}", output.display()))?;
    let dependencies = args.value("--export-dependency-info").map(PathBuf::from);
    if let Some(path) = &dependencies {
        remove_previous_outputs(path, &output);
    }
    let catalogs = catalogs(args);
    if let Some(name) = args.value("--app-icon") {
        let declared = catalogs.iter().flat_map(Catalog::assets).any(|(_, asset)| {
            asset.name == name
                && (asset.kind == Kind::AppIcon
                    || asset
                        .dir
                        .extension()
                        .is_some_and(|e| e == "brandassets" || e == "stickersiconset"))
        });
        if !declared {
            return Err(format!(
                "none of the input catalogs contains an app icon set or icon stack named {name:?}"
            ));
        }
    }
    let devices = target_devices(args);
    let mut written = Vec::new();
    let mut info = Map::new();
    for (flag, key) in [
        ("--accent-color", "NSAccentColorName"),
        ("--widget-background-color", "NSWidgetBackgroundColorName"),
    ] {
        if let Some(name) = args.value(flag)
            && catalogs
                .iter()
                .flat_map(Catalog::assets)
                .any(|(chain, asset)| {
                    asset.kind == Kind::Color
                        && asset.has_content
                        && qualified_name(&chain, asset) == name
                })
        {
            info.insert(key.into(), json!(name));
        }
    }

    let platform = args.value("--platform").unwrap_or_default();
    let icon_name = args.value("--app-icon");
    let alternates = alternate_icons(&catalogs, icon_name, args);
    let mut car = Car::new(
        if platform == "macosx" {
            Family::Mac
        } else {
            Family::Ios
        },
        platform_name(platform),
        args.value("--minimum-deployment-target")
            .unwrap_or_default(),
    );
    let mut compiled = HashSet::new();
    let modern = super::modern::compile(
        &catalogs,
        icon_name,
        platform,
        &output,
        &mut written,
        &mut car,
        &mut compiled,
    )?;
    let icon_written = icon_name.is_some_and(|name| {
        let Some(set) = app_icon(&catalogs, name) else {
            return false;
        };
        match platform {
            "iphoneos" | "iphonesimulator" => {
                if modern.contains(name) {
                    info.extend(ios_icon_info(name, &devices));
                    return true;
                }
                if set.dir.extension().is_some_and(|e| e == "stickersiconset") {
                    return super::stickers::icon(set, name, &output, &mut written, &mut info);
                }
                let ok = if args.value("--standalone-icon-behavior") == Some("all") {
                    write_all_ios_icons(set, name, &output, &mut written)
                } else {
                    write_ios_icon(set, name, &output, &mut written)
                };
                if ok {
                    info.extend(ios_icon_info(name, &devices));
                }
                ok
            }
            "macosx" => {
                let ok = write_mac_icon(set, name, &output, &mut written);
                if ok {
                    info.insert("CFBundleIconFile".into(), json!(name));
                }
                ok
            }
            // watchOS reads the icon from the car alone.
            "watchos" | "watchsimulator" => true,
            _ => false,
        }
    });
    let icon_in_car = icon_name.is_some_and(|name| {
        modern.contains(name)
            || app_icon(&catalogs, name).is_some_and(|set| {
                if set.dir.extension().is_some_and(|e| e == "stickersiconset") {
                    super::stickers::store_icon(&mut car, name, set, &mut compiled)
                } else {
                    add_app_icon(&mut car, name, set, &devices, platform, &mut compiled)
                }
            })
    });
    let mut alternates_in_car = Vec::new();
    for name in &alternates {
        if modern.contains(*name) {
            alternates_in_car.push(*name);
        } else if let Some(set) = app_icon(&catalogs, name)
            && add_app_icon(&mut car, name, set, &devices, platform, &mut compiled)
        {
            alternates_in_car.push(*name);
        }
    }
    for (key, value) in icon_names_info(
        icon_name.filter(|_| icon_in_car),
        &alternates_in_car,
        &devices,
        platform,
    ) {
        match (info.get_mut(&key), value) {
            (Some(Value::Object(dict)), Value::Object(more)) => dict.extend(more),
            (_, value) => {
                info.insert(key, value);
            }
        }
    }
    for catalog in &catalogs {
        add_assets(catalog, &mut car, &devices, platform, &mut compiled);
    }
    super::stickers::compile(
        &catalogs,
        args,
        &output,
        &mut written,
        &mut info,
        &mut compiled,
    )?;
    if !car.is_empty() {
        let path = output.join("Assets.car");
        write(&path, &car.write(0))?;
        written.push(path);
    }
    let mut warnings = Vec::new();
    for catalog in &catalogs {
        let report = Report::of(
            catalog,
            icon_name,
            icon_written && icon_in_car,
            &compiled,
            &alternates,
        );
        if let Some(text) = report.warning() {
            warnings.push(format!("{}: warning: {text}", catalog.path.display()));
        }
    }

    if let Some(path) = args.value("--output-partial-info-plist") {
        write(
            Path::new(path),
            xml_plist::of(&Value::Object(info)).as_bytes(),
        )?;
    }
    if let Some(path) = &dependencies {
        write(path, &dependency_info(&args.inputs, &written))?;
    }
    if !warnings.is_empty() {
        println!("/* com.apple.actool.document.warnings */");
        for warning in warnings {
            println!("{warning}");
        }
    }
    println!("/* com.apple.actool.compilation-results */");
    for path in &written {
        println!("{}", path.display());
    }
    println!();
    Ok(())
}

/// The app icon set `--app-icon` names.
fn app_icon<'a>(catalogs: &'a [Catalog], name: &str) -> Option<&'a Asset> {
    catalogs
        .iter()
        .flat_map(|c| c.assets().into_iter().map(|(_, asset)| asset))
        .find(|a| a.kind == Kind::AppIcon && a.name == name && a.has_content)
}

/// The alternate app icons the app has: those `--alternate-app-icon` names,
/// or with `--include-all-app-icons` every icon set but the app's own.
fn alternate_icons<'a>(
    catalogs: &'a [Catalog],
    primary: Option<&str>,
    args: &'a Args,
) -> Vec<&'a str> {
    if !args.has("--include-all-app-icons") {
        return args.values("--alternate-app-icon");
    }
    let mut names: Vec<&str> = catalogs
        .iter()
        .flat_map(|c| c.assets().into_iter().map(|(_, asset)| asset))
        .filter(|a| a.kind == Kind::AppIcon && a.has_content && Some(a.name.as_str()) != primary)
        .map(|a| a.name.as_str())
        .collect();
    names.dedup();
    names
}

/// One image of an app icon set as it goes in the car: the idiom and
/// device class it's for, its size in points, scale and appearance.
struct IconImage<'a> {
    idiom: u16,
    subtype: u16,
    points: f64,
    scale: u16,
    appearance: Appearance,
    entry: &'a super::catalog::Entry,
}

/// The slots of a watchOS app icon set with an image for each size, as
/// Xcode 27's actool fills them: each slot's role, size in points, scale and
/// device, and the device class CoreUI keys its image by. The 38mm launcher
/// image goes in for no device class, so it's the one for every watch
/// without a launcher image of its own. An image that fills no slot stays
/// out, as actool leaves it unassigned.
const WATCH_SLOTS: &[(&str, &str, &str, Option<&str>, u16)] = &[
    ("notificationCenter", "24x24", "2x", Some("38mm"), 320),
    ("notificationCenter", "27.5x27.5", "2x", Some("42mm"), 384),
    ("notificationCenter", "33x33", "2x", Some("45mm"), 484),
    ("companionSettings", "29x29", "2x", None, 0),
    ("companionSettings", "29x29", "3x", None, 0),
    ("appLauncher", "40x40", "2x", Some("38mm"), 0),
    ("appLauncher", "44x44", "2x", Some("40mm"), 340),
    ("appLauncher", "46x46", "2x", Some("41mm"), 430),
    ("appLauncher", "50x50", "2x", Some("44mm"), 390),
    ("appLauncher", "51x51", "2x", Some("45mm"), 484),
    ("appLauncher", "54x54", "2x", Some("49mm"), 502),
    ("quickLook", "86x86", "2x", Some("38mm"), 320),
    ("quickLook", "98x98", "2x", Some("42mm"), 384),
    ("quickLook", "108x108", "2x", Some("44mm"), 390),
    ("quickLook", "117x117", "2x", Some("45mm"), 484),
    ("quickLook", "129x129", "2x", Some("49mm"), 502),
];

/// The device class of the watchOS app icon slot a `watch` entry fills, or
/// none when it fills none.
fn watch_slot(entry: &super::catalog::Entry) -> Option<u16> {
    WATCH_SLOTS
        .iter()
        .find(|(role, size, scale, subtype, _)| {
            entry.idiom == "watch"
                && entry.role.as_deref() == Some(*role)
                && entry.size.as_deref() == Some(*size)
                && entry.scale.as_deref() == Some(*scale)
                && entry.subtype.as_deref() == *subtype
        })
        .map(|&(.., class)| class)
}

/// The images of an app icon set for the platform and devices, as Xcode
/// puts them in the car. A single-size iOS icon is one 1024-point image for
/// each device; a set with an image for each size has its iPhone, iPad and
/// App Store images, and its 60-point 3x one again at 2x for the iPhone XR's
/// device class (1792). A macOS icon has its `mac` images. A single-size
/// watchOS icon is one 1024-point watch image; a set with an image for each
/// size has those that fill [`WATCH_SLOTS`], and its App Store image.
fn icon_images<'a>(set: &'a Asset, devices: &[String], platform: &str) -> Vec<IconImage<'a>> {
    let targeted = |device: &str| devices.iter().any(|d| d == device);
    let watch = matches!(platform, "watchos" | "watchsimulator");
    let mut images = Vec::new();
    for entry in &set.entries {
        let slot = watch.then(|| watch_slot(entry)).flatten();
        if entry.filename.is_none() || (entry.other_traits && slot.is_none()) {
            continue;
        }
        let appearance = match entry.appearances.as_slice() {
            [] => Appearance::Any,
            [(kind, value)] if kind == "luminosity" && value == "dark" => Appearance::Dark,
            [(kind, value)] if kind == "luminosity" && value == "tinted" => Appearance::Tinted,
            _ => continue,
        };
        let Some(points) = entry
            .size
            .as_deref()
            .and_then(|s| s.split('x').next())
            .and_then(|w| w.parse::<f64>().ok())
        else {
            continue;
        };
        let scale = entry
            .scale
            .as_deref()
            .and_then(|s| s.trim_end_matches('x').parse::<u16>().ok())
            .unwrap_or(1);
        let mut push = |idiom: u16, subtype: u16, points: f64, scale: u16| {
            images.push(IconImage {
                idiom,
                subtype,
                points,
                scale,
                appearance,
                entry,
            });
        };
        match (platform, entry.idiom.as_str()) {
            ("iphoneos" | "iphonesimulator", "universal")
                if entry.platform.as_deref().is_none_or(|p| p == "ios") =>
            {
                for (device, idiom) in [("iphone", 1), ("ipad", 2)] {
                    if targeted(device) {
                        push(idiom, 0, points, 1);
                    }
                }
            }
            ("iphoneos" | "iphonesimulator", "iphone") if targeted("iphone") => {
                push(1, 0, points, scale);
                if (points - 60.0).abs() < f64::EPSILON && scale == 3 {
                    push(1, 1792, 90.0, 2);
                }
            }
            ("iphoneos" | "iphonesimulator", "ipad") if targeted("ipad") => {
                push(2, 0, points, scale);
            }
            ("iphoneos" | "iphonesimulator", "ios-marketing") => push(6, 0, points, 1),
            ("macosx", "mac") if scale <= 2 => push(0, 0, points, scale),
            // A watch icon has no dark or tinted look; actool leaves those
            // images out.
            ("watchos" | "watchsimulator", _) if appearance != Appearance::Any => {}
            ("watchos" | "watchsimulator", "universal")
                if entry.platform.as_deref() == Some("watchos")
                    && entry.size.as_deref() == Some("1024x1024")
                    && targeted("watch") =>
            {
                push(5, 0, points, 1);
            }
            ("watchos" | "watchsimulator", "watch") if targeted("watch") => {
                if let Some(class) = slot {
                    push(5, class, points, scale);
                }
            }
            ("watchos" | "watchsimulator", "watch-marketing")
                if entry.size.as_deref() == Some("1024x1024") =>
            {
                push(6, 0, points, 1);
            }
            _ => {}
        }
    }
    images
}

/// Put the app icon set `set` in the car as `name`: each of its images, and
/// for each idiom the list of sizes it has, each size numbered by its rank
/// among the set's sizes. False when it has no image for the platform, or
/// one can't be read.
fn add_app_icon<'a>(
    car: &mut Car,
    name: &str,
    set: &'a Asset,
    devices: &[String],
    platform: &str,
    compiled: &mut HashSet<&'a Path>,
) -> bool {
    let images = icon_images(set, devices, platform);
    let mut decoded = Vec::with_capacity(images.len());
    for image in &images {
        let Some(bitmap) = image
            .entry
            .filename
            .as_ref()
            .and_then(|f| std::fs::read(set.dir.join(f)).ok())
            .and_then(|bytes| raster::decode(&bytes).ok())
            .map(|rgba| Bitmap::from_rgba(&rgba))
        else {
            return false;
        };
        decoded.push(bitmap);
    }
    if images.is_empty() {
        return false;
    }
    let Some(identifier) = car.facet(name, Part::Icon) else {
        return false;
    };
    let mut sizes: Vec<f64> = images.iter().map(|i| i.points).collect();
    sizes.sort_by(f64::total_cmp);
    sizes.dedup();
    let index = |points: f64| {
        let rank = sizes.iter().position(|s| s.total_cmp(&points).is_eq());
        u16::try_from(rank.unwrap_or(0) + 1).unwrap_or(0)
    };
    let mut groups: BTreeMap<(u16, u16), Vec<(u32, u16)>> = BTreeMap::new();
    for (image, bitmap) in images.iter().zip(&decoded) {
        let variant = Variant {
            appearance: image.appearance,
            scale: image.scale,
            idiom: image.idiom,
            ..Variant::ANY
        };
        let file = image.entry.filename.as_deref().unwrap_or_default();
        car.icon(
            file,
            identifier,
            variant,
            image.subtype,
            index(image.points),
            bitmap,
        );
        // Whole points, as Xcode lists the iPad Pro's 83.5.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let size = (image.points as u32, index(image.points));
        let list = groups.entry((image.idiom, image.subtype)).or_default();
        if !list.contains(&size) {
            list.push(size);
        }
    }
    for ((idiom, subtype), mut list) in groups {
        list.sort_by_key(|&(_, index)| index);
        car.multisized(name, identifier, idiom, subtype, &list);
    }
    compiled.insert(set.dir.as_path());
    true
}

/// The Info.plist keys that name the icons in the car: `CFBundleIconName`
/// on macOS; on watchOS the primary and alternate icons in `CFBundleIcons`;
/// and on iOS the alternate icons, by name, beside the primary icon's keys
/// of each device the app targets.
fn icon_names_info(
    primary: Option<&str>,
    alternates: &[&str],
    devices: &[String],
    platform: &str,
) -> Map<String, Value> {
    let mut info = Map::new();
    if platform == "macosx" {
        if let Some(name) = primary {
            info.insert("CFBundleIconName".into(), json!(name));
        }
        return info;
    }
    let mut named = Map::new();
    for name in alternates {
        named.insert((*name).to_string(), json!({ "CFBundleIconName": name }));
    }
    if matches!(platform, "watchos" | "watchsimulator") {
        let mut icons = Map::new();
        if let Some(name) = primary {
            icons.insert(
                "CFBundlePrimaryIcon".into(),
                json!({ "CFBundleIconName": name }),
            );
        }
        if !named.is_empty() {
            icons.insert("CFBundleAlternateIcons".into(), Value::Object(named));
        }
        if !icons.is_empty() {
            info.insert("CFBundleIcons".into(), Value::Object(icons));
        }
        return info;
    }
    if alternates.is_empty() {
        return info;
    }
    for (key, device) in [("CFBundleIcons", "iphone"), ("CFBundleIcons~ipad", "ipad")] {
        if devices.iter().any(|d| d == device) {
            info.insert(
                key.into(),
                json!({ "CFBundleAlternateIcons": Value::Object(named.clone()) }),
            );
        }
    }
    info
}

/// The two files actool writes for an iOS app icon, whichever devices the
/// app targets: `AppIcon60x60@2x.png` for iPhone and
/// `AppIcon76x76@2x~ipad.png` for iPad. Each is the set's image of that size,
/// as it is, or else its 1024-point image scaled down. False when the set
/// has neither, or an image can't be read.
fn write_ios_icon(set: &Asset, name: &str, output: &Path, written: &mut Vec<PathBuf>) -> bool {
    let usable = |e: &&super::catalog::Entry| e.filename.is_some() && !e.appearance;
    let large = set.entries.iter().filter(usable).find(|e| {
        e.size.as_deref() == Some("1024x1024")
            && (e.idiom == "ios-marketing"
                || (e.idiom == "universal" && e.platform.as_deref().is_none_or(|p| p == "ios")))
    });
    let mut source: Option<Option<raster::Rgba>> = None;
    for (idiom, size, pixels, file) in [
        ("iphone", "60x60", 120, format!("{name}60x60@2x.png")),
        ("ipad", "76x76", 152, format!("{name}76x76@2x~ipad.png")),
    ] {
        let exact = set.entries.iter().filter(usable).find(|e| {
            e.idiom == idiom && e.size.as_deref() == Some(size) && e.scale.as_deref() == Some("2x")
        });
        let read = |entry: &super::catalog::Entry| {
            entry
                .filename
                .as_ref()
                .and_then(|f| std::fs::read(set.dir.join(f)).ok())
        };
        let bytes = if let Some(bytes) = exact.and_then(read) {
            bytes
        } else {
            let Some(large) = large else { return false };
            let decoded = source
                .get_or_insert_with(|| read(large).and_then(|bytes| raster::decode(&bytes).ok()));
            let Some(decoded) = decoded else { return false };
            match raster::encode(&raster::resize(decoded, pixels, pixels)) {
                Ok(bytes) => bytes,
                Err(_) => return false,
            }
        };
        let path = output.join(file);
        if write(&path, &bytes).is_err() {
            return false;
        }
        written.push(path);
    }
    true
}

/// Extensions request every standalone icon, including legacy notification
/// sizes. Unscaled universal icons use the generated phone and tablet
/// files; explicit slots retain their declared sizes. Marketing slots
/// remain in Assets.car.
fn write_all_ios_icons(set: &Asset, name: &str, output: &Path, written: &mut Vec<PathBuf>) -> bool {
    let single_size =
        |entry: &super::catalog::Entry| entry.idiom == "universal" && entry.scale.is_none();
    if set.entries.iter().any(single_size) && !write_ios_icon(set, name, output, written) {
        return false;
    }
    for entry in &set.entries {
        if single_size(entry) {
            continue;
        }
        let Some(source) = entry
            .filename
            .as_ref()
            .filter(|_| !entry.appearance && !entry.other_traits)
        else {
            continue;
        };
        let suffix = match entry.idiom.as_str() {
            "iphone" | "universal" => "",
            "ipad" => "~ipad",
            _ => continue,
        };
        let Some(size) = entry.size.as_deref() else {
            continue;
        };
        let scale = entry
            .scale
            .as_deref()
            .filter(|s| *s != "1x")
            .map_or_else(String::new, |s| format!("@{s}"));
        let file = format!("{name}{size}{scale}{suffix}.png");
        let Ok(path) = crate::cli::file_name::inside(output, &file) else {
            return false;
        };
        if written.contains(&path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(set.dir.join(source)) else {
            return false;
        };
        if write(&path, &bytes).is_err() {
            return false;
        }
        written.push(path);
    }
    true
}

/// The `.icns` file of a macOS app icon, `<name>.icns`, with the sizes
/// Xcode's actool stores beside the car: each the set's `mac` image of that
/// many pixels, as it is, or else its largest scaled down. False when the
/// set has no `mac` image that can be read.
fn write_mac_icon(set: &Asset, name: &str, output: &Path, written: &mut Vec<PathBuf>) -> bool {
    let sources: Vec<(Vec<u8>, raster::Rgba)> = set
        .entries
        .iter()
        .filter(|e| e.idiom == "mac" && !e.appearance)
        .filter_map(|e| std::fs::read(set.dir.join(e.filename.as_ref()?)).ok())
        .filter_map(|bytes| {
            let rgba = raster::decode(&bytes).ok()?;
            Some((bytes, rgba))
        })
        .collect();
    let Some((_, largest)) = sources.iter().max_by_key(|(_, rgba)| rgba.width) else {
        return false;
    };
    let mut images = Vec::new();
    for &(points, scale, _, _) in icns::SLOTS {
        let side = points * scale;
        let exact = sources
            .iter()
            .find(|(_, rgba)| rgba.width == side && rgba.height == side);
        let (png, rgba) = if let Some((png, rgba)) = exact {
            (png.clone(), rgba.clone())
        } else {
            let rgba = raster::resize(largest, side, side);
            let Ok(png) = raster::encode(&rgba) else {
                return false;
            };
            (png, rgba)
        };
        images.push(icns::Image {
            points,
            scale,
            rgba,
            png,
        });
    }
    let path = output.join(format!("{name}.icns"));
    if write(&path, &icns::icns(&images)).is_err() {
        return false;
    }
    written.push(path);
    true
}

/// The Info.plist keys actool writes for those files. The icon's name goes
/// with the devices the app targets.
fn ios_icon_info(name: &str, devices: &[String]) -> Map<String, Value> {
    let primary = |files: &[String], device: &str| {
        let mut icon = json!({ "CFBundleIconFiles": files });
        if devices.iter().any(|d| d == device) {
            icon["CFBundleIconName"] = json!(name);
        }
        json!({ "CFBundlePrimaryIcon": icon })
    };
    let iphone = format!("{name}60x60");
    let ipad = format!("{name}76x76");
    let mut info = Map::new();
    info.insert(
        "CFBundleIcons".into(),
        primary(std::slice::from_ref(&iphone), "iphone"),
    );
    info.insert(
        "CFBundleIcons~ipad".into(),
        primary(&[iphone, ipad], "ipad"),
    );
    info
}

/// The name the metadata gives a platform, as Xcode's actool spells it.
fn platform_name(platform: &str) -> &'static str {
    match platform {
        "macosx" => "macosx",
        "appletvos" | "appletvsimulator" => "atv",
        "watchos" | "watchsimulator" => "watch",
        "xros" | "xrsimulator" => "vision",
        _ => "ios",
    }
}

/// Add a catalog's colors, images and symbols to `car`, and the folders of
/// the assets that went in to `compiled`. An asset whose name is in already,
/// from another catalog, stays out.
fn add_assets<'a>(
    catalog: &'a Catalog,
    car: &mut Car,
    devices: &[String],
    platform: &str,
    compiled: &mut HashSet<&'a Path>,
) {
    for (chain, asset) in catalog.assets() {
        if !asset.has_content {
            continue;
        }
        let name = qualified_name(&chain, asset);
        let added = match asset.kind {
            Kind::Color => add_color(car, &name, asset, devices, platform),
            Kind::Image => match asset.symbol {
                Some(mode) => add_symbol(car, &name, asset, devices, platform, mode),
                None => add_image(car, &name, asset, devices, platform),
            },
            Kind::Data => add_data(car, &name, asset, devices, platform),
            Kind::AppIcon | Kind::Other => false,
        };
        if added {
            compiled.insert(asset.dir.as_path());
        }
    }
}

/// A color set's color: components, or the name of a system color.
enum Color {
    Components(ColorSpace, Vec<f64>),
    System(String),
}

fn add_color(car: &mut Car, name: &str, asset: &Asset, devices: &[String], platform: &str) -> bool {
    let colors: Vec<(Variant, Color)> = ordered(&asset.colors, |c| &c.idiom)
        .into_iter()
        .filter_map(|c| {
            let variant = variant(
                &c.idiom,
                &c.appearances,
                c.other_traits,
                1,
                devices,
                platform,
            )?;
            let value = c.color.as_ref()?;
            let color = if let Some(system) = value.get("reference").and_then(Value::as_str) {
                Color::System(system.to_string())
            } else {
                let (space, components) = color(value)?;
                Color::Components(space, components)
            };
            Some((variant, color))
        })
        .collect();
    if colors.is_empty() {
        return false;
    }
    let Some(identifier) = car.facet(name, Part::Color) else {
        return false;
    };
    for (variant, color) in colors {
        match color {
            Color::Components(space, components) => {
                car.color(name, identifier, variant, space, &components);
            }
            Color::System(system) => car.system_color(name, identifier, variant, &system),
        }
    }
    true
}

fn image_variant(
    entry: &Entry,
    devices: &[String],
    platform: &str,
) -> Option<(Variant, Option<u16>)> {
    let scale = match entry.scale.as_deref() {
        Some("1x") => Some(1),
        Some("2x") => Some(2),
        Some("3x") => Some(3),
        _ => None,
    };
    if entry.size_classes != SizeClasses::ANY
        && !matches!(
            platform,
            "iphoneos" | "iphonesimulator" | "xros" | "xrsimulator"
        )
    {
        return None;
    }
    let mut variant = variant(
        &entry.idiom,
        &entry.appearances,
        entry.other_traits,
        scale.unwrap_or(1),
        devices,
        platform,
    )?;
    variant.size_classes = entry.size_classes;
    variant.direction = entry.direction;
    Some((variant, scale))
}

fn add_image(car: &mut Car, name: &str, asset: &Asset, devices: &[String], platform: &str) -> bool {
    let rendering = match asset.rendering.as_deref() {
        Some("template") => Rendering::Template,
        Some("original") => Rendering::Original,
        _ => Rendering::Automatic,
    };
    let mut images = Vec::new();
    let mut photos = Vec::new();
    let mut vectors = Vec::new();
    let mut drawings = Vec::new();
    for entry in ordered(&asset.entries, |e| &e.idiom) {
        let Some(filename) = entry.filename.as_deref() else {
            continue;
        };
        let Some((variant, scale)) = image_variant(entry, devices, platform) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(asset.dir.join(filename)) else {
            continue;
        };
        if let Some(format) = Format::of(filename) {
            let Ok(drawing) = Drawing::parse(format, bytes.clone()) else {
                continue;
            };
            vectors.push((variant, filename, format, bytes));
            drawings.push(Drawn {
                variant,
                scale,
                filename,
                drawing,
            });
        } else if Path::new(filename)
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("png"))
            && let Ok(image) = raster::decode(&bytes)
        {
            let source = Source {
                vector: false,
                preserved: asset.preserves_vector,
            };
            images.push((variant, filename, Bitmap::from_rgba(&image), source));
        } else if let Some(photo) = Photo::read(&bytes) {
            photos.push((variant, filename, photo, bytes));
        }
    }
    let source = Source {
        vector: true,
        preserved: asset.preserves_vector,
    };
    for (variant, filename, bitmap) in draw(&drawings, scales(platform)) {
        images.push((variant, filename, bitmap, source));
    }
    if images.is_empty() && photos.is_empty() {
        return false;
    }
    let Some(identifier) = car.facet(name, Part::Image) else {
        return false;
    };
    for (variant, filename, image, source) in images {
        car.image(filename, identifier, variant, &image, rendering, source);
    }
    for (variant, filename, photo, bytes) in photos {
        car.photo(filename, identifier, variant, &photo, &bytes, rendering);
    }
    // A set that preserves vector data keeps each file, for the scale it's
    // for; any other keeps one per variant, for no scale.
    let mut kept: Vec<Variant> = Vec::new();
    for (variant, filename, format, bytes) in vectors {
        if !asset.preserves_vector {
            let any_scale = Variant {
                scale: 0,
                ..variant
            };
            if kept.contains(&any_scale) {
                continue;
            }
            kept.push(any_scale);
        }
        car.vector(
            filename,
            identifier,
            variant,
            format,
            &bytes,
            asset.preserves_vector,
        );
    }
    true
}

/// A data set's files, each for its idiom, typed as its entry says or as
/// its extension makes it.
fn add_data(car: &mut Car, name: &str, asset: &Asset, devices: &[String], platform: &str) -> bool {
    let mut files = Vec::new();
    for entry in ordered(&asset.entries, |e| &e.idiom) {
        let Some(filename) = entry.filename.as_deref() else {
            continue;
        };
        let Some(variant) = variant(&entry.idiom, &[], entry.other_traits, 1, devices, platform)
        else {
            continue;
        };
        let Ok(bytes) = std::fs::read(asset.dir.join(filename)) else {
            continue;
        };
        let type_identifier = entry
            .type_identifier
            .clone()
            .unwrap_or_else(|| uti::of(filename));
        files.push((variant, type_identifier, bytes));
    }
    if files.is_empty() {
        return false;
    }
    let Some(identifier) = car.facet(name, Part::Image) else {
        return false;
    };
    for (variant, type_identifier, bytes) in files {
        car.data(identifier, variant, &type_identifier, &bytes);
    }
    true
}

/// A set's PDF or SVG, parsed.
struct Drawn<'a> {
    variant: Variant,
    /// The scale the set gives it, or none for one drawn at every scale.
    scale: Option<u16>,
    filename: &'a str,
    drawing: Drawing,
}

/// The bitmaps actool draws from a set's PDFs and SVGs, one per scale the
/// platform has. A file for no scale is drawn at each. A file for one scale
/// is as many pixels as it has points at that scale, and each scale with no
/// file of its own is drawn from the file nearest it, the larger on a tie.
fn draw<'a>(drawings: &[Drawn<'a>], scales: &[u16]) -> Vec<(Variant, &'a str, Bitmap)> {
    let mut plan: Vec<(&Drawn, u16)> = Vec::new();
    let mut by_variant: Vec<Vec<&Drawn>> = Vec::new();
    for drawn in drawings {
        if drawn.scale.is_none() {
            plan.extend(scales.iter().map(|s| (drawn, *s)));
            continue;
        }
        let same = |d: &&Drawn| {
            d.variant
                == Variant {
                    scale: d.variant.scale,
                    ..drawn.variant
                }
        };
        match by_variant
            .iter_mut()
            .find(|group| group.first().is_some_and(same))
        {
            Some(group) => group.push(drawn),
            None => by_variant.push(vec![drawn]),
        }
    }
    for group in &by_variant {
        for &target in scales {
            let nearest = group.iter().min_by_key(|d| {
                let own = d.scale.unwrap_or(1);
                (own.abs_diff(target), std::cmp::Reverse(own))
            });
            if let Some(drawn) = nearest {
                plan.push((drawn, target));
            }
        }
    }
    plan.into_iter()
        .filter_map(|(drawn, target)| {
            // SVG dimensions are in points even in an explicitly scaled slot.
            let source_scale = match drawn.drawing {
                Drawing::Svg(_) => 1,
                Drawing::Pdf(_) => drawn.scale.unwrap_or(1),
            };
            let factor = f32::from(target) / f32::from(source_scale);
            let bitmap = drawn.drawing.render(factor).ok()?;
            let variant = Variant {
                scale: target,
                ..drawn.variant
            };
            Some((variant, drawn.filename, bitmap))
        })
        .collect()
}

/// The scales a platform's screens have, which actool draws a vector image
/// at.
fn scales(platform: &str) -> &'static [u16] {
    match platform {
        "iphoneos" | "iphonesimulator" => &[1, 2, 3],
        "macosx" | "appletvos" | "appletvsimulator" => &[1, 2],
        _ => &[2],
    }
}

/// A symbol set: each master its template draws, for each variant it has.
fn add_symbol(
    car: &mut Car,
    name: &str,
    asset: &Asset,
    devices: &[String],
    platform: &str,
    mode: SymbolRendering,
) -> bool {
    let sizing = glyph::Sizing::of(platform);
    let symbols: Vec<(Variant, &str, Vec<Glyph>)> = ordered(&asset.entries, |e| &e.idiom)
        .into_iter()
        .filter_map(|e| {
            let filename = e.filename.as_deref()?;
            let variant = variant(
                &e.idiom,
                &e.appearances,
                e.other_traits,
                1,
                devices,
                platform,
            )?;
            let bytes = std::fs::read(asset.dir.join(filename)).ok()?;
            Some((variant, filename, glyph::masters(&bytes, sizing).ok()?))
        })
        .collect();
    if symbols.is_empty() {
        return false;
    }
    let Some(identifier) = car.symbol(name) else {
        return false;
    };
    for (variant, filename, glyphs) in symbols {
        for glyph in &glyphs {
            car.glyph(filename, identifier, variant, glyph, mode);
        }
    }
    true
}

/// A set's entries with the universal ones last, so that where a platform's
/// keys can't tell idioms apart, as macOS's can't, its own idiom wins.
fn ordered<T>(entries: &[T], idiom: impl Fn(&T) -> &String) -> Vec<&T> {
    let mut out: Vec<&T> = entries.iter().collect();
    out.sort_by_key(|e| idiom(e) == "universal");
    out
}

/// The rendition an entry is, or none when it's for a device the app
/// doesn't target or varies in a way the stand-in doesn't compile.
fn variant(
    idiom: &str,
    appearances: &[(String, String)],
    other_traits: bool,
    scale: u16,
    devices: &[String],
    platform: &str,
) -> Option<Variant> {
    // Macs have no 3x displays, so Xcode leaves those images out.
    if other_traits || (scale == 3 && platform == "macosx") {
        return None;
    }
    let ios = matches!(platform, "iphoneos" | "iphonesimulator");
    let targeted = devices.iter().any(|d| d == idiom);
    let idiom = match idiom {
        "universal" => 0,
        "iphone" if targeted => 1,
        "ipad" if targeted => 2,
        "tv" if targeted => 3,
        // Xcode keeps CarPlay's variants in an iOS app's catalog.
        "car" if ios => 4,
        "watch" if targeted => 5,
        "mac" if targeted && platform == "macosx" => 0,
        _ => return None,
    };
    let (mut dark, mut high) = (None, false);
    for (kind, value) in appearances {
        match (kind.as_str(), value.as_str()) {
            ("luminosity", "dark") => dark = Some(true),
            ("luminosity", "light") => dark = Some(false),
            ("contrast", "high") => high = true,
            _ => return None,
        }
    }
    let appearance = match (dark, high) {
        (None, false) => Appearance::Any,
        (Some(true), false) => Appearance::Dark,
        (Some(false), false) => Appearance::Light,
        (None, true) => Appearance::HighContrastAny,
        (Some(true), true) => Appearance::HighContrastDark,
        (Some(false), true) => return None,
    };
    Some(Variant {
        appearance,
        scale,
        idiom,
        ..Variant::ANY
    })
}

/// A color set's `color` as its color space and components, alpha last, or
/// none for one that names a system color.
pub(super) fn color(color: &Value) -> Option<(ColorSpace, Vec<f64>)> {
    let space = match color
        .get("color-space")
        .and_then(Value::as_str)
        .unwrap_or("srgb")
    {
        "srgb" => ColorSpace::Srgb,
        "display-p3" => ColorSpace::DisplayP3,
        "extended-srgb" => ColorSpace::ExtendedSrgb,
        "extended-linear-srgb" => ColorSpace::ExtendedLinearSrgb,
        "gray-gamma-22" => ColorSpace::GrayGamma22,
        "extended-gray" => ColorSpace::ExtendedGray,
        _ => return None,
    };
    let names: &[&str] = if matches!(space, ColorSpace::GrayGamma22 | ColorSpace::ExtendedGray) {
        &["white", "alpha"]
    } else {
        &["red", "green", "blue", "alpha"]
    };
    let components = color.get("components")?;
    let values = names
        .iter()
        .map(|n| component(components.get(*n)?, *n == "alpha"))
        .collect::<Option<Vec<f64>>>()?;
    Some((space, values))
}

/// One component the way actool reads it: a decimal as a 32-bit float, and
/// a hex or whole number as eight bits out of 255. Alpha is always a
/// decimal.
fn component(value: &Value, alpha: bool) -> Option<f64> {
    let text = match value {
        Value::String(text) => text.trim(),
        #[allow(clippy::cast_possible_truncation)] // actool keeps 32 bits
        Value::Number(n) => return Some(f64::from(n.as_f64()? as f32)),
        _ => return None,
    };
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return Some(f64::from(u8::from_str_radix(hex, 16).ok()?) / 255.0);
    }
    if alpha || text.contains('.') {
        return text.parse::<f32>().ok().map(f64::from);
    }
    text.parse::<u8>().ok().map(|n| f64::from(n) / 255.0)
}

/// What one catalog's assets missed.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Report {
    pub icon_missing: bool,
    pub alternate_icons: usize,
    /// Colors that name a system color, or are only for traits the stand-in
    /// doesn't compile.
    pub colors: usize,
    /// Images and symbols with no file the stand-in could read: GIFs and
    /// other formats, or a PDF, SVG or symbol template it couldn't parse.
    pub images: usize,
    pub other: usize,
}

impl Report {
    pub(super) fn of(
        catalog: &Catalog,
        icon_name: Option<&str>,
        icon_written: bool,
        compiled: &HashSet<&Path>,
        alternates: &[&str],
    ) -> Report {
        let mut report = Report::default();
        for asset in catalog.compiled() {
            let done = compiled.contains(asset.dir.as_path());
            match asset.kind {
                Kind::AppIcon if Some(asset.name.as_str()) == icon_name => {
                    report.icon_missing = !icon_written;
                }
                Kind::AppIcon if alternates.contains(&asset.name.as_str()) && !done => {
                    report.alternate_icons += 1;
                }
                Kind::Color if !done => report.colors += 1,
                Kind::Image if !done => report.images += 1,
                // actool leaves out the icon sets no option names.
                Kind::Data | Kind::Other if !done => report.other += 1,
                Kind::AppIcon | Kind::Color | Kind::Image | Kind::Data | Kind::Other => {}
            }
        }
        report
    }

    /// The warning, or none when the app has everything actool would have
    /// given it.
    pub(super) fn warning(&self) -> Option<String> {
        let counted = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some((format!("1 {one}"), 1)),
            n => Some((format!("{n} {many}"), n)),
        };
        let parts: Vec<(String, usize)> = [
            self.icon_missing.then(|| ("the app icon".to_string(), 1)),
            counted(
                self.alternate_icons,
                "alternate app icon",
                "alternate app icons",
            ),
            counted(self.colors, "color", "colors"),
            counted(
                self.images,
                "image that isn't a PNG, JPEG, HEIF, PDF or SVG",
                "images that aren't PNGs, JPEGs, HEIFs, PDFs or SVGs",
            ),
            counted(self.other, "other asset", "other assets"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let missing = match parts.as_slice() {
            [] => return None,
            [(one, n)] => format!("{one} {}", if *n > 1 { "are" } else { "is" }),
            [rest @ .., (last, _)] => format!(
                "{} and {last} are",
                rest.iter()
                    .map(|(text, _)| text.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        Some(format!(
            "Linux builds don't compile everything in an asset catalog yet, so {missing} \
             missing from the app."
        ))
    }
}

/// ld64's dependency-info format, which Swift Build reads to know what the
/// compile read and wrote: a version record, a record per input catalog,
/// and one per file written.
fn dependency_info(inputs: &[PathBuf], outputs: &[PathBuf]) -> Vec<u8> {
    let mut out = vec![0x00];
    out.extend_from_slice(b"sweetpad-actool\0");
    for (opcode, path) in inputs
        .iter()
        .map(|p| (0x10, p))
        .chain(outputs.iter().map(|p| (0x40, p)))
    {
        out.push(opcode);
        out.extend_from_slice(path.display().to_string().as_bytes());
        out.push(0);
    }
    out
}

/// Remove what the last compile wrote into `output`, as its dependency file
/// lists it, so an image taken out of the catalog doesn't stay in the app.
fn remove_previous_outputs(dependencies: &Path, output: &Path) {
    let Ok(bytes) = std::fs::read(dependencies) else {
        return;
    };
    for record in bytes.split(|b| *b == 0) {
        let Some((&opcode, path)) = record.split_first() else {
            continue;
        };
        let path = PathBuf::from(String::from_utf8_lossy(path).into_owned());
        if opcode == 0x40 && path.starts_with(output) {
            let _ = std::fs::remove_file(&path);
            let mut parent = path.parent();
            while let Some(dir) = parent.filter(|p| *p != output && p.starts_with(output)) {
                if std::fs::remove_dir(dir).is_err() {
                    break;
                }
                parent = dir.parent();
            }
        }
    }
}
