//! What a document's features become in the archive, for the ones without a
//! recording from Xcode's ibtool in `fixtures/ibtool`.
use super::*;

fn compile_xib(body: &str, resources: &str) -> Result<Vec<read::Object>, String> {
    let document = sweetpad_lib::xcscheme::parse(&format!(
        r#"<document type="com.apple.InterfaceBuilder3.CocoaTouch.XIB"><objects>{body}</objects><resources>{resources}</resources></document>"#
    ))
    .unwrap();
    xib::compile(&document, &Options::default(), None).map(|bytes| read::parse(&bytes))
}

fn value<'a>(object: &'a read::Object, key: &str) -> &'a Read {
    &object
        .values
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("missing {key} in {object:?}"))
        .1
}

fn child<'a>(objects: &'a [read::Object], object: &read::Object, key: &str) -> &'a read::Object {
    match value(object, key) {
        Read::Object(id) => &objects[*id],
        other => panic!("{key} isn't a reference: {other:?}"),
    }
}

fn class<'a>(objects: &'a [read::Object], name: &str) -> &'a read::Object {
    objects
        .iter()
        .find(|o| o.class == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

fn text(object: &read::Object) -> &str {
    match value(object, "NS.bytes") {
        Read::Data(bytes) => std::str::from_utf8(bytes).unwrap(),
        other => panic!("not a string: {other:?}"),
    }
}

fn channel(color: &read::Object, key: &str) -> f32 {
    match value(color, key) {
        Read::Float(value) => *value,
        other => panic!("{key} isn't a float: {other:?}"),
    }
}

const FRAME: &str = r#"<rect key="frame" x="0" y="0" width="100" height="40"/>"#;

#[test]
fn a_display_p3_color_is_archived_in_extended_srgb() {
    let objects = compile_xib(
        &format!(
            r#"<view id="v">{FRAME}<color key="backgroundColor" red="1" green="0" blue="0" alpha="1" colorSpace="custom" customColorSpace="displayP3"/></view>"#
        ),
        "",
    )
    .unwrap();
    let color = child(&objects, class(&objects, "UIView"), "UIBackgroundColor");
    for (key, expected) in [("UIRed", 1.093), ("UIGreen", -0.2267), ("UIBlue", -0.1501)] {
        let actual = channel(color, key);
        assert!((actual - expected).abs() < 5e-4, "{key} is {actual}");
    }
}

#[test]
fn a_button_configuration_keeps_its_attributed_title() {
    let objects = compile_xib(
        &format!(
            r#"<button id="b">{FRAME}<buttonConfiguration key="configuration" style="plain">
            <attributedString key="attributedTitle"><fragment content="Buy now"><attributes><font key="NSFont" size="20" name="Georgia"/></attributes></fragment></attributedString>
            </buttonConfiguration></button>"#
        ),
        "",
    )
    .unwrap();
    let configuration = class(&objects, "UIButtonConfiguration");
    let title = child(&objects, configuration, "UIButtonConfigurationTitle");
    assert_eq!(text(child(&objects, title, "NSString")), "Buy now");
    let attributes = child(&objects, title, "NSAttributes");
    assert!(!attributes.values.is_empty());
    let subtitle = child(&objects, configuration, "UIButtonConfigurationSubtitle");
    assert_eq!(text(child(&objects, subtitle, "NSString")), "");
}

#[test]
fn a_configured_button_resolves_a_system_color_tint() {
    let objects = compile_xib(
        &format!(
            r#"<button id="b">{FRAME}<color key="tintColor" systemColor="systemRedColor"/><buttonConfiguration key="configuration" style="filled" title="Go"/></button>"#
        ),
        r#"<systemColor name="systemRedColor"><color red="1" green="0.25" blue="0.125" alpha="1" colorSpace="custom" customColorSpace="sRGB"/></systemColor>"#,
    )
    .unwrap();
    let configuration = class(&objects, "UIButtonConfiguration");
    let background = child(&objects, configuration, "UIButtonConfigurationBackground");
    let color = child(&objects, background, "backgroundColor");
    let channels = ["UIRed", "UIGreen", "UIBlue"].map(|key| channel(color, key).to_bits());
    assert_eq!(channels, [1.0_f32, 0.25, 0.125].map(f32::to_bits));
}

#[test]
fn a_runtime_attribute_image_is_a_symbol_when_the_resources_say_so() {
    let body = format!(
        r#"<view id="v">{FRAME}<userDefinedRuntimeAttributes><userDefinedRuntimeAttribute type="image" keyPath="icon" value="star"/></userDefinedRuntimeAttributes></view>"#
    );
    let symbol = compile_xib(
        &body,
        r#"<image name="star" catalog="system" width="128" height="116"/>"#,
    )
    .unwrap();
    let image = class(&symbol, "UIImageNibPlaceholder");
    assert_eq!(
        text(child(&symbol, image, "UISystemSymbolResourceName")),
        "star"
    );
    let asset = compile_xib(&body, r#"<image name="star" width="10" height="10"/>"#).unwrap();
    let image = class(&asset, "UIImageNibPlaceholder");
    assert!(!matches!(
        value(image, "UISystemSymbolResourceName"),
        Read::Object(_)
    ));
}

#[test]
fn only_an_unused_keyboard_layout_guide_is_left_to_uikit() {
    let guide = r#"<viewLayoutGuide key="keyboard" id="k"/>"#;
    let label = format!(
        r#"<subviews><label id="l" translatesAutoresizingMaskIntoConstraints="NO">{FRAME}</label></subviews>"#
    );
    compile_xib(&format!(r#"<view id="v">{FRAME}{label}{guide}</view>"#), "").unwrap();
    let error = compile_xib(
        &format!(
            r#"<view id="v">{FRAME}{label}{guide}<constraints><constraint id="c" firstItem="k" firstAttribute="top" secondItem="l" secondAttribute="bottom"/></constraints></view>"#
        ),
        "",
    )
    .unwrap_err();
    assert!(
        error.contains("k, which isn't in this view") || error.contains("keyboard"),
        "{error}"
    );
}

#[test]
fn a_loose_tab_bar_item_is_a_top_level_object_of_its_scene() {
    let out = TempDir::new("sweetpad-ibtool-loose-item");
    let source = out.join("Main.storyboard");
    std::fs::write(
        &source,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><document type="com.apple.InterfaceBuilder3.CocoaTouch.Storyboard.XIB" initialViewController="c"><scenes><scene sceneID="s"><objects>
            <viewController id="c"><view key="view" id="v">{FRAME}</view><connections><outlet property="item" destination="t" id="o"/></connections></viewController>
            <tabBarItem title="Loose" id="t"/><placeholder placeholderIdentifier="IBFirstResponder" id="r" sceneMemberID="firstResponder"/>
            </objects></scene></scenes></document>"#
        ),
    )
    .unwrap();
    let args = Args {
        compilation_directory: Some(out.to_path_buf()),
        module: "App".to_string(),
        ..Args::default()
    };
    compile(&source, &args).unwrap();
    let nib = std::fs::read_dir(out.join("Main.storyboardc"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| !name.to_string_lossy().contains("-view-"))
                && path.extension().is_some_and(|e| e == "nib")
        })
        .unwrap();
    let objects = read::parse(&std::fs::read(nib).unwrap());
    let item = objects
        .iter()
        .position(|o| o.class == "UITabBarItem")
        .unwrap();
    assert_eq!(text(child(&objects, &objects[item], "UITitle")), "Loose");
    assert!(objects.iter().any(|o| {
        o.class == "UIRuntimeOutletConnection" && value(o, "UIDestination") == &Read::Object(item)
    }));
}
