//! The value-type options of `@Parameter`, which Xcode registers as type-specific metadata.

use super::{Value, json, literal, localized, text};

/// A `Measurement` unit class, its unit type, and the symbol of each unit case.
type Unit = (&'static str, u8, &'static [(&'static str, &'static str)]);

/// Each `Measurement` unit class, its unit type, and the symbol Xcode registers for each of
/// `IntentParameter`'s unit cases. The values come from building `ParameterOptionsProbe`, and
/// keep Foundation's code points, such as the ohm sign.
#[rustfmt::skip]
#[allow(clippy::unicode_not_nfc)]
const UNITS: &[Unit] = &[
    ("Foundation.UnitLength", 1, &[("astronomicalUnits", "ua"), ("centimeters", "cm"), ("decameters", "dam"), ("decimeters", "dm"), ("fathoms", "ftm"), ("feet", "ft"), ("furlongs", "fur"), ("hectometers", "hm"), ("inches", "in"), ("kilometers", "km"), ("lightyears", "ly"), ("megameters", "Mm"), ("meters", "m"), ("micrometers", "µm"), ("miles", "mi"), ("millimeters", "mm"), ("nanometers", "nm"), ("nauticalMiles", "NM"), ("parsecs", "pc"), ("picometers", "pm"), ("scandinavianMiles", "smi"), ("yards", "yd")]),
    ("Foundation.UnitMass", 2, &[("carats", "ct"), ("centigrams", "cg"), ("decigrams", "dg"), ("grams", "g"), ("kilograms", "kg"), ("metricTons", "t"), ("micrograms", "µg"), ("milligrams", "mg"), ("nanograms", "ng"), ("ounces", "oz"), ("ouncesTroy", "oz t"), ("picograms", "pg"), ("pounds", "lb"), ("shortTons", "ton"), ("slugs", "slug"), ("stones", "st")]),
    ("Foundation.UnitTemperature", 3, &[("celsius", "°C"), ("fahrenheit", "°F"), ("kelvin", "K")]),
    ("Foundation.UnitVolume", 4, &[("acreFeet", "af"), ("bushels", "bsh"), ("centiliters", "cL"), ("cubicCentimeters", "cm³"), ("cubicDecimeters", "dm³"), ("cubicFeet", "ft³"), ("cubicInches", "in³"), ("cubicKilometers", "km³"), ("cubicMeters", "m³"), ("cubicMiles", "mi³"), ("cubicMillimeters", "mm³"), ("cubicYards", "yd³"), ("cups", "cup"), ("deciliters", "dL"), ("fluidOunces", "fl oz"), ("gallons", "gal"), ("imperialFluidOunces", "fl oz"), ("imperialGallons", "gal"), ("imperialPints", "pt"), ("imperialQuarts", "qt"), ("imperialTablespoons", "tbsp"), ("imperialTeaspoons", "tsp"), ("kiloliters", "kL"), ("liters", "L"), ("megaliters", "ML"), ("metricCups", "metric cup"), ("milliliters", "mL"), ("pints", "pt"), ("quarts", "qt"), ("tablespoons", "tbsp"), ("teaspoons", "tsp")]),
    ("Foundation.UnitSpeed", 5, &[("kilometersPerHour", "km/h"), ("knots", "kn"), ("metersPerSecond", "m/s"), ("milesPerHour", "mph")]),
    ("Foundation.UnitEnergy", 6, &[("calories", "cal"), ("joules", "J"), ("kilocalories", "kCal"), ("kilojoules", "kJ"), ("kilowattHours", "kWh")]),
    ("Foundation.UnitDuration", 7, &[("hours", "hr"), ("microseconds", "µs"), ("milliseconds", "ms"), ("minutes", "min"), ("nanoseconds", "ns"), ("picoseconds", "ps"), ("seconds", "s")]),
    ("Foundation.UnitAcceleration", 8, &[("gravity", "g"), ("metersPerSecondSquared", "m/s²")]),
    ("Foundation.UnitAngle", 9, &[("arcMinutes", "ʹ"), ("arcSeconds", "ʺ"), ("degrees", "°"), ("gradians", "grad"), ("radians", "rad"), ("revolutions", "rev")]),
    ("Foundation.UnitArea", 10, &[("acres", "ac"), ("ares", "a"), ("hectares", "ha"), ("squareCentimeters", "cm²"), ("squareFeet", "ft²"), ("squareInches", "in²"), ("squareKilometers", "km²"), ("squareMegameters", "Mm²"), ("squareMeters", "m²"), ("squareMicrometers", "µm²"), ("squareMiles", "mi²"), ("squareMillimeters", "mm²"), ("squareNanometers", "nm²"), ("squareYards", "yd²")]),
    ("Foundation.UnitConcentrationMass", 11, &[("gramsPerLiter", "g/L"), ("milligramsPerDeciliter", "mg/dL")]),
    ("Foundation.UnitDispersion", 12, &[("partsPerMillion", "ppm")]),
    ("Foundation.UnitElectricCharge", 13, &[("ampereHours", "Ah"), ("coulombs", "C"), ("kiloampereHours", "kAh"), ("megaampereHours", "MAh"), ("microampereHours", "µAh"), ("milliampereHours", "mAh")]),
    ("Foundation.UnitElectricCurrent", 14, &[("amperes", "A"), ("kiloamperes", "kA"), ("megaamperes", "MA"), ("microamperes", "µA"), ("milliamperes", "mA")]),
    ("Foundation.UnitElectricPotentialDifference", 15, &[("kilovolts", "kV"), ("megavolts", "MV"), ("microvolts", "µV"), ("millivolts", "mV"), ("volts", "V")]),
    ("Foundation.UnitElectricResistance", 16, &[("kiloohms", "kΩ"), ("megaohms", "MΩ"), ("microohms", "µΩ"), ("milliohms", "mΩ"), ("ohms", "Ω")]),
    ("Foundation.UnitFrequency", 17, &[("framesPerSecond", "fps"), ("gigahertz", "GHz"), ("hertz", "Hz"), ("kilohertz", "kHz"), ("megahertz", "MHz"), ("microhertz", "µHz"), ("millihertz", "mHz"), ("nanohertz", "nHz"), ("terahertz", "THz")]),
    ("Foundation.UnitFuelEfficiency", 18, &[("litersPer100Kilometers", "L/100km"), ("milesPerGallon", "mpg"), ("milesPerImperialGallon", "mpg")]),
    ("Foundation.UnitIlluminance", 19, &[("lux", "lx")]),
    ("Foundation.UnitInformationStorage", 20, &[("bits", "bit"), ("bytes", "B"), ("exabits", "Eb"), ("exabytes", "EB"), ("exbibits", "Eib"), ("exbibytes", "EiB"), ("gibibits", "Gib"), ("gibibytes", "GiB"), ("gigabits", "Gb"), ("gigabytes", "GB"), ("kibibits", "Kib"), ("kibibytes", "KiB"), ("kilobits", "kb"), ("kilobytes", "kB"), ("mebibits", "Mib"), ("mebibytes", "MiB"), ("megabits", "Mb"), ("megabytes", "MB"), ("nibbles", "nibble"), ("pebibits", "Pib"), ("pebibytes", "PiB"), ("petabits", "Pb"), ("petabytes", "PB"), ("tebibits", "Tib"), ("tebibytes", "TiB"), ("terabits", "Tb"), ("terabytes", "TB"), ("yobibits", "Yib"), ("yobibytes", "YiB"), ("yottabits", "Yb"), ("yottabytes", "YB"), ("zebibits", "Zib"), ("zebibytes", "ZiB"), ("zettabits", "Zb"), ("zettabytes", "ZB")]),
    ("Foundation.UnitPower", 21, &[("femtowatts", "fW"), ("gigawatts", "GW"), ("horsepower", "hp"), ("kilowatts", "kW"), ("megawatts", "MW"), ("microwatts", "µW"), ("milliwatts", "mW"), ("nanowatts", "nW"), ("picowatts", "pW"), ("terawatts", "TW"), ("watts", "W")]),
    ("Foundation.UnitPressure", 22, &[("bars", "bar"), ("gigapascals", "GPa"), ("hectopascals", "hPa"), ("inchesOfMercury", "inHg"), ("kilopascals", "kPa"), ("megapascals", "MPa"), ("millibars", "mbar"), ("millimetersOfMercury", "mmHg"), ("newtonsPerMetersSquared", "N/m²"), ("poundsForcePerSquareInch", "psi")]),
];

/// `IntentParameter.DurationUnit`, which Xcode registers by case name.
const DURATION_UNITS: [&str; 7] = [
    "hours",
    "microseconds",
    "milliseconds",
    "minutes",
    "nanoseconds",
    "picoseconds",
    "seconds",
];

/// The options this module encodes.
pub(super) const LABELS: [&str; 14] = [
    "controlStyle",
    "currencyCodes",
    "defaultUnit",
    "defaultUnitAdjustForLocale",
    "defaultValue",
    "displayName",
    "displayStyle",
    "inclusiveRange",
    "kind",
    "mode",
    "supportedTypeIdentifiers",
    "supportsNegativeNumbers",
    "unit",
    "unitAdjustForLocale",
];

/// The value type of `Measurement<Unit>`, for a unit class Xcode registers.
pub(super) fn measurement_type(name: &str) -> Option<Value> {
    let unit = name
        .strip_prefix("Foundation.Measurement<")?
        .strip_suffix('>')?;
    UNITS
        .iter()
        .find(|(class, ..)| *class == unit)
        .map(|(_, unit_type, _)| json!({"measurement":{"wrapper":{"unitType":unit_type}}}))
}

/// A number as Xcode writes it, with no fraction for a whole value.
pub(super) fn number(value: f64) -> Value {
    #[allow(clippy::cast_possible_truncation)]
    if value.fract() == 0.0 && value.abs() < 1e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn constant_number(value: &Value, label: &str) -> Result<f64, String> {
    literal(value)?
        .parse::<f64>()
        .map_err(|_| format!("{label} must be a constant number"))
}

fn flag(value: &Value, label: &str) -> Result<u8, String> {
    match (text(&value["valueKind"]), text(&value["value"])) {
        ("RawLiteral", "true") => Ok(1),
        ("RawLiteral", "false") => Ok(0),
        _ => Err(format!("{label} must be a constant Boolean")),
    }
}

fn case<'a>(value: &'a Value, label: &str, cases: &[&str]) -> Result<(usize, &'a str), String> {
    let name = text(&value["value"]["name"]);
    cases
        .iter()
        .position(|c| *c == name)
        .filter(|_| value["valueKind"] == "Enum")
        .map(|index| (index, name))
        .ok_or_else(|| format!("{label} must be a constant case Xcode registers, not '{name}'"))
}

fn strings(value: &Value, label: &str) -> Result<Value, String> {
    if value["valueKind"] != "Array" {
        return Err(format!("{label} must be a constant array of strings"));
    }
    let elements = super::array(&value["value"])
        .iter()
        .map(|item| literal(item).map(|s| json!({"string":{"wrapper":s}})))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"array":{"elements":elements}}))
}

/// Which option applies to which value type, as the SDK's initializers allow.
fn applies(label: &str, kind: &Value) -> bool {
    let primitive = kind["primitive"]["wrapper"]["typeIdentifier"].as_u64();
    let intents = kind["intents"]["wrapper"]["typeIdentifier"].as_u64();
    let duration = kind.pointer("/entity/wrapper/typeName") == Some(&json!("Swift.Duration"));
    match label {
        "controlStyle" => matches!(primitive, Some(2 | 7)),
        "inclusiveRange" => matches!(primitive, Some(2 | 7)) || intents == Some(14),
        "currencyCodes" => intents == Some(14),
        "kind" => matches!(primitive, Some(8 | 9)),
        "mode" => intents == Some(3),
        "displayName" => primitive == Some(1),
        "displayStyle" => primitive == Some(10),
        "supportedTypeIdentifiers" => intents == Some(12),
        "defaultUnit" => duration || kind.get("measurement").is_some(),
        _ => kind.get("measurement").is_some(),
    }
}

/// A measurement's unit type, locale adjustment, units and sign, and its default value.
fn measurement<'a>(
    given: &impl Fn(&str) -> Option<&'a Value>,
    unit_type: u64,
    push: &mut impl FnMut(&str, Value),
) -> Result<Option<Value>, String> {
    let (_, _, symbols) = UNITS
        .iter()
        .find(|(_, t, _)| u64::from(*t) == unit_type)
        .unwrap();
    let cases: Vec<&str> = symbols.iter().map(|(c, _)| *c).collect();
    push("MeasurementUnitType", json!({"int":{"wrapper":unit_type}}));
    let adjust = match given("unitAdjustForLocale").or_else(|| given("defaultUnitAdjustForLocale"))
    {
        Some(value) => flag(value, "unitAdjustForLocale")?,
        None => 0,
    };
    push(
        "MeasurementUnitAdjustsForLocale",
        json!({"int":{"wrapper":adjust}}),
    );
    for (label, key) in [
        ("unit", "MeasurementUnitSymbol"),
        ("defaultUnit", "MeasurementDefaultUnitSymbol"),
    ] {
        if let Some(value) = given(label) {
            let (index, _) = case(value, label, &cases)?;
            push(key, json!({"string":{"wrapper":symbols[index].1}}));
        }
    }
    if let Some(value) = given("supportsNegativeNumbers") {
        push(
            "MeasurementSupportsNegativeNumbers",
            json!({"int":{"wrapper":flag(value, "supportsNegativeNumbers")?}}),
        );
    }
    if let Some(value) = given("defaultValue") {
        return Ok(Some(number(constant_number(value, "defaultValue")?)));
    }
    Ok(None)
}

/// The number, currency, date, person, placemark, Boolean and file options.
fn formats<'a>(
    given: &impl Fn(&str) -> Option<&'a Value>,
    element: &Value,
    push: &mut impl FnMut(&str, Value),
) -> Result<(), String> {
    if let Some(value) = given("controlStyle") {
        let styles: &[&str] = if element["primitive"]["wrapper"]["typeIdentifier"] == 2 {
            &["stepper", "field"]
        } else {
            &["stepper", "field", "slider"]
        };
        push(
            "NumberControlStyle",
            json!({"int":{"wrapper":case(value, "controlStyle", styles)?.0}}),
        );
    }
    if let Some(range) = given("inclusiveRange") {
        let [lower, upper] = super::array(&range["value"]) else {
            return Err("inclusiveRange must be a constant pair of numbers".into());
        };
        if range["valueKind"] != "Tuple" {
            return Err("inclusiveRange must be a constant pair of numbers".into());
        }
        push(
            "NumberLowerBound",
            json!({"double":{"wrapper":number(constant_number(lower, "inclusiveRange")?)}}),
        );
        push(
            "NumberUpperBound",
            json!({"double":{"wrapper":number(constant_number(upper, "inclusiveRange")?)}}),
        );
        push("NumberRangeType", json!({"int":{"wrapper":0}}));
    }
    if let Some(value) = given("currencyCodes") {
        push(
            "CurrencyAmountCurrencyCodes",
            strings(value, "currencyCodes")?,
        );
    }
    if let Some(value) = given("kind") {
        push(
            "DateFormat",
            json!({"int":{"wrapper":case(value, "kind", &["date", "time", "dateTime"])?.0}}),
        );
    }
    if let Some(value) = given("mode") {
        let (_, mode) = case(
            value,
            "mode",
            &["contact", "email", "phone", "emailOrPhone"],
        )?;
        push("PersonParameterMode", json!({"string":{"wrapper":mode}}));
    }
    if let Some(value) = given("displayStyle") {
        push(
            "CLPlacemarkDisplayStyle",
            json!({"int":{"wrapper":case(value, "displayStyle", &["name", "address", "city"])?.0}}),
        );
    }
    if let Some(value) = given("displayName") {
        if value["valueKind"] != "InitCall" {
            return Err("displayName must be a constant Bool.IntentDisplayName".into());
        }
        for (label, key) in [
            ("true", "BoolTrueDisplayName"),
            ("false", "BoolFalseDisplayName"),
        ] {
            let name = super::argument(value, label)
                .ok_or("displayName must name both values")
                .and_then(|v| literal(v).map_err(|_| "displayName must name both values"))?;
            push(
                key,
                json!({"staticDeferredLocalizedString":{"wrapper":localized(&name)}}),
            );
        }
    }
    if let Some(value) = given("supportedTypeIdentifiers") {
        push(
            "FileSupportedTypes",
            strings(value, "supportedTypeIdentifiers")?,
        );
    }
    Ok(())
}

/// Adds what the parameter's value-type options register. Returns whether a measurement
/// default was given, which marks the parameter as having a default.
pub(super) fn encode(
    arguments: &[Value],
    kind: &Value,
    parameter: &mut Value,
) -> Result<bool, String> {
    let element = kind
        .pointer("/array/wrapper/memberValueType")
        .unwrap_or(kind);
    let given = |label: &str| {
        arguments
            .iter()
            .find(|a| a["label"] == label && a["valueKind"] != "NilLiteral")
    };
    let mut metadata = Vec::new();
    let mut push = |key: &str, value: Value| {
        metadata.extend([json!(format!("LNValueTypeMetadataKey{key}")), value]);
    };
    for label in LABELS {
        if given(label).is_some() && !applies(label, element) {
            return Err(format!(
                "unsupported App Intents parameter option '{label}' for this value type"
            ));
        }
    }
    let default = if let Some(unit_type) = kind["measurement"]["wrapper"]["unitType"].as_u64() {
        measurement(&given, unit_type, &mut push)?
    } else {
        if let Some(value) = given("defaultUnit") {
            let (_, name) = case(value, "defaultUnit", &DURATION_UNITS)?;
            push(
                "MeasurementDefaultUnitSymbol",
                json!({"string":{"wrapper":name}}),
            );
        }
        None
    };
    formats(&given, element, &mut push)?;
    if let Some(default) = &default {
        metadata.extend([
            json!("LNValueTypeSpecificMetadataKeyDefaultValue"),
            json!({"double":{"wrapper":default}}),
        ]);
    }
    parameter["typeSpecificMetadata"]
        .as_array_mut()
        .unwrap()
        .extend(metadata);
    Ok(default.is_some())
}
