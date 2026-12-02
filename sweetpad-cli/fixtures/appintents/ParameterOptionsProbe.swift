import AppIntents
import CoreLocation
import Foundation
import UniformTypeIdentifiers

struct UnitsAccelerationProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsAccelerationProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitAcceleration>
    @Parameter(title: "Optional") var optional: Measurement<UnitAcceleration>?
    @Parameter(title: "List") var list: [Measurement<UnitAcceleration>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .gravity, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitAcceleration>
    @Parameter(title: "Fixed default", unit: .metersPerSecondSquared) var fixedDefault: Measurement<UnitAcceleration>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitAcceleration>
    @Parameter(title: "gravity", defaultValue: 1.5, defaultUnit: .gravity, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gravity: Measurement<UnitAcceleration>
    @Parameter(title: "metersPerSecondSquared", defaultValue: 1.5, defaultUnit: .metersPerSecondSquared, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_metersPerSecondSquared: Measurement<UnitAcceleration>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsAngleProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsAngleProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitAngle>
    @Parameter(title: "Optional") var optional: Measurement<UnitAngle>?
    @Parameter(title: "List") var list: [Measurement<UnitAngle>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .arcMinutes, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitAngle>
    @Parameter(title: "Fixed default", unit: .revolutions) var fixedDefault: Measurement<UnitAngle>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitAngle>
    @Parameter(title: "arcMinutes", defaultValue: 1.5, defaultUnit: .arcMinutes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_arcMinutes: Measurement<UnitAngle>
    @Parameter(title: "arcSeconds", defaultValue: 1.5, defaultUnit: .arcSeconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_arcSeconds: Measurement<UnitAngle>
    @Parameter(title: "degrees", defaultValue: 1.5, defaultUnit: .degrees, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_degrees: Measurement<UnitAngle>
    @Parameter(title: "gradians", defaultValue: 1.5, defaultUnit: .gradians, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gradians: Measurement<UnitAngle>
    @Parameter(title: "radians", defaultValue: 1.5, defaultUnit: .radians, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_radians: Measurement<UnitAngle>
    @Parameter(title: "revolutions", defaultValue: 1.5, defaultUnit: .revolutions, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_revolutions: Measurement<UnitAngle>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsAreaProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsAreaProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitArea>
    @Parameter(title: "Optional") var optional: Measurement<UnitArea>?
    @Parameter(title: "List") var list: [Measurement<UnitArea>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .acres, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitArea>
    @Parameter(title: "Fixed default", unit: .squareYards) var fixedDefault: Measurement<UnitArea>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitArea>
    @Parameter(title: "acres", defaultValue: 1.5, defaultUnit: .acres, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_acres: Measurement<UnitArea>
    @Parameter(title: "ares", defaultValue: 1.5, defaultUnit: .ares, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_ares: Measurement<UnitArea>
    @Parameter(title: "hectares", defaultValue: 1.5, defaultUnit: .hectares, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_hectares: Measurement<UnitArea>
    @Parameter(title: "squareCentimeters", defaultValue: 1.5, defaultUnit: .squareCentimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareCentimeters: Measurement<UnitArea>
    @Parameter(title: "squareFeet", defaultValue: 1.5, defaultUnit: .squareFeet, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareFeet: Measurement<UnitArea>
    @Parameter(title: "squareInches", defaultValue: 1.5, defaultUnit: .squareInches, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareInches: Measurement<UnitArea>
    @Parameter(title: "squareKilometers", defaultValue: 1.5, defaultUnit: .squareKilometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareKilometers: Measurement<UnitArea>
    @Parameter(title: "squareMegameters", defaultValue: 1.5, defaultUnit: .squareMegameters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareMegameters: Measurement<UnitArea>
    @Parameter(title: "squareMeters", defaultValue: 1.5, defaultUnit: .squareMeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareMeters: Measurement<UnitArea>
    @Parameter(title: "squareMicrometers", defaultValue: 1.5, defaultUnit: .squareMicrometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareMicrometers: Measurement<UnitArea>
    @Parameter(title: "squareMiles", defaultValue: 1.5, defaultUnit: .squareMiles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareMiles: Measurement<UnitArea>
    @Parameter(title: "squareMillimeters", defaultValue: 1.5, defaultUnit: .squareMillimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareMillimeters: Measurement<UnitArea>
    @Parameter(title: "squareNanometers", defaultValue: 1.5, defaultUnit: .squareNanometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareNanometers: Measurement<UnitArea>
    @Parameter(title: "squareYards", defaultValue: 1.5, defaultUnit: .squareYards, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_squareYards: Measurement<UnitArea>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsConcentrationMassProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsConcentrationMassProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitConcentrationMass>
    @Parameter(title: "Optional") var optional: Measurement<UnitConcentrationMass>?
    @Parameter(title: "List") var list: [Measurement<UnitConcentrationMass>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .gramsPerLiter, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitConcentrationMass>
    @Parameter(title: "Fixed default", unit: .milligramsPerDeciliter) var fixedDefault: Measurement<UnitConcentrationMass>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitConcentrationMass>
    @Parameter(title: "gramsPerLiter", defaultValue: 1.5, defaultUnit: .gramsPerLiter, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gramsPerLiter: Measurement<UnitConcentrationMass>
    @Parameter(title: "milligramsPerDeciliter", defaultValue: 1.5, defaultUnit: .milligramsPerDeciliter, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milligramsPerDeciliter: Measurement<UnitConcentrationMass>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsDispersionProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsDispersionProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitDispersion>
    @Parameter(title: "Optional") var optional: Measurement<UnitDispersion>?
    @Parameter(title: "List") var list: [Measurement<UnitDispersion>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .partsPerMillion, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitDispersion>
    @Parameter(title: "Fixed default", unit: .partsPerMillion) var fixedDefault: Measurement<UnitDispersion>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitDispersion>
    @Parameter(title: "partsPerMillion", defaultValue: 1.5, defaultUnit: .partsPerMillion, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_partsPerMillion: Measurement<UnitDispersion>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsDurationProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsDurationProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitDuration>
    @Parameter(title: "Optional") var optional: Measurement<UnitDuration>?
    @Parameter(title: "List") var list: [Measurement<UnitDuration>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .hours, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitDuration>
    @Parameter(title: "Fixed default", unit: .seconds) var fixedDefault: Measurement<UnitDuration>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitDuration>
    @Parameter(title: "hours", defaultValue: 1.5, defaultUnit: .hours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_hours: Measurement<UnitDuration>
    @Parameter(title: "microseconds", defaultValue: 1.5, defaultUnit: .microseconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microseconds: Measurement<UnitDuration>
    @Parameter(title: "milliseconds", defaultValue: 1.5, defaultUnit: .milliseconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliseconds: Measurement<UnitDuration>
    @Parameter(title: "minutes", defaultValue: 1.5, defaultUnit: .minutes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_minutes: Measurement<UnitDuration>
    @Parameter(title: "nanoseconds", defaultValue: 1.5, defaultUnit: .nanoseconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nanoseconds: Measurement<UnitDuration>
    @Parameter(title: "picoseconds", defaultValue: 1.5, defaultUnit: .picoseconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_picoseconds: Measurement<UnitDuration>
    @Parameter(title: "seconds", defaultValue: 1.5, defaultUnit: .seconds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_seconds: Measurement<UnitDuration>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsElectricChargeProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsElectricChargeProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitElectricCharge>
    @Parameter(title: "Optional") var optional: Measurement<UnitElectricCharge>?
    @Parameter(title: "List") var list: [Measurement<UnitElectricCharge>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .ampereHours, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitElectricCharge>
    @Parameter(title: "Fixed default", unit: .milliampereHours) var fixedDefault: Measurement<UnitElectricCharge>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitElectricCharge>
    @Parameter(title: "ampereHours", defaultValue: 1.5, defaultUnit: .ampereHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_ampereHours: Measurement<UnitElectricCharge>
    @Parameter(title: "coulombs", defaultValue: 1.5, defaultUnit: .coulombs, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_coulombs: Measurement<UnitElectricCharge>
    @Parameter(title: "kiloampereHours", defaultValue: 1.5, defaultUnit: .kiloampereHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kiloampereHours: Measurement<UnitElectricCharge>
    @Parameter(title: "megaampereHours", defaultValue: 1.5, defaultUnit: .megaampereHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megaampereHours: Measurement<UnitElectricCharge>
    @Parameter(title: "microampereHours", defaultValue: 1.5, defaultUnit: .microampereHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microampereHours: Measurement<UnitElectricCharge>
    @Parameter(title: "milliampereHours", defaultValue: 1.5, defaultUnit: .milliampereHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliampereHours: Measurement<UnitElectricCharge>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsElectricCurrentProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsElectricCurrentProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitElectricCurrent>
    @Parameter(title: "Optional") var optional: Measurement<UnitElectricCurrent>?
    @Parameter(title: "List") var list: [Measurement<UnitElectricCurrent>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .amperes, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitElectricCurrent>
    @Parameter(title: "Fixed default", unit: .milliamperes) var fixedDefault: Measurement<UnitElectricCurrent>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitElectricCurrent>
    @Parameter(title: "amperes", defaultValue: 1.5, defaultUnit: .amperes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_amperes: Measurement<UnitElectricCurrent>
    @Parameter(title: "kiloamperes", defaultValue: 1.5, defaultUnit: .kiloamperes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kiloamperes: Measurement<UnitElectricCurrent>
    @Parameter(title: "megaamperes", defaultValue: 1.5, defaultUnit: .megaamperes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megaamperes: Measurement<UnitElectricCurrent>
    @Parameter(title: "microamperes", defaultValue: 1.5, defaultUnit: .microamperes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microamperes: Measurement<UnitElectricCurrent>
    @Parameter(title: "milliamperes", defaultValue: 1.5, defaultUnit: .milliamperes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliamperes: Measurement<UnitElectricCurrent>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsElectricPotentialDifferenceProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsElectricPotentialDifferenceProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "Optional") var optional: Measurement<UnitElectricPotentialDifference>?
    @Parameter(title: "List") var list: [Measurement<UnitElectricPotentialDifference>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .kilovolts, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "Fixed default", unit: .volts) var fixedDefault: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "kilovolts", defaultValue: 1.5, defaultUnit: .kilovolts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilovolts: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "megavolts", defaultValue: 1.5, defaultUnit: .megavolts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megavolts: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "microvolts", defaultValue: 1.5, defaultUnit: .microvolts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microvolts: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "millivolts", defaultValue: 1.5, defaultUnit: .millivolts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_millivolts: Measurement<UnitElectricPotentialDifference>
    @Parameter(title: "volts", defaultValue: 1.5, defaultUnit: .volts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_volts: Measurement<UnitElectricPotentialDifference>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsElectricResistanceProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsElectricResistanceProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitElectricResistance>
    @Parameter(title: "Optional") var optional: Measurement<UnitElectricResistance>?
    @Parameter(title: "List") var list: [Measurement<UnitElectricResistance>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .kiloohms, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitElectricResistance>
    @Parameter(title: "Fixed default", unit: .ohms) var fixedDefault: Measurement<UnitElectricResistance>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitElectricResistance>
    @Parameter(title: "kiloohms", defaultValue: 1.5, defaultUnit: .kiloohms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kiloohms: Measurement<UnitElectricResistance>
    @Parameter(title: "megaohms", defaultValue: 1.5, defaultUnit: .megaohms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megaohms: Measurement<UnitElectricResistance>
    @Parameter(title: "microohms", defaultValue: 1.5, defaultUnit: .microohms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microohms: Measurement<UnitElectricResistance>
    @Parameter(title: "milliohms", defaultValue: 1.5, defaultUnit: .milliohms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliohms: Measurement<UnitElectricResistance>
    @Parameter(title: "ohms", defaultValue: 1.5, defaultUnit: .ohms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_ohms: Measurement<UnitElectricResistance>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsEnergyProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsEnergyProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitEnergy>
    @Parameter(title: "Optional") var optional: Measurement<UnitEnergy>?
    @Parameter(title: "List") var list: [Measurement<UnitEnergy>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .calories, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitEnergy>
    @Parameter(title: "Fixed default", unit: .kilowattHours) var fixedDefault: Measurement<UnitEnergy>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitEnergy>
    @Parameter(title: "calories", defaultValue: 1.5, defaultUnit: .calories, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_calories: Measurement<UnitEnergy>
    @Parameter(title: "joules", defaultValue: 1.5, defaultUnit: .joules, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_joules: Measurement<UnitEnergy>
    @Parameter(title: "kilocalories", defaultValue: 1.5, defaultUnit: .kilocalories, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilocalories: Measurement<UnitEnergy>
    @Parameter(title: "kilojoules", defaultValue: 1.5, defaultUnit: .kilojoules, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilojoules: Measurement<UnitEnergy>
    @Parameter(title: "kilowattHours", defaultValue: 1.5, defaultUnit: .kilowattHours, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilowattHours: Measurement<UnitEnergy>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsFrequencyProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsFrequencyProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitFrequency>
    @Parameter(title: "Optional") var optional: Measurement<UnitFrequency>?
    @Parameter(title: "List") var list: [Measurement<UnitFrequency>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .framesPerSecond, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitFrequency>
    @Parameter(title: "Fixed default", unit: .terahertz) var fixedDefault: Measurement<UnitFrequency>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitFrequency>
    @Parameter(title: "framesPerSecond", defaultValue: 1.5, defaultUnit: .framesPerSecond, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_framesPerSecond: Measurement<UnitFrequency>
    @Parameter(title: "gigahertz", defaultValue: 1.5, defaultUnit: .gigahertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gigahertz: Measurement<UnitFrequency>
    @Parameter(title: "hertz", defaultValue: 1.5, defaultUnit: .hertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_hertz: Measurement<UnitFrequency>
    @Parameter(title: "kilohertz", defaultValue: 1.5, defaultUnit: .kilohertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilohertz: Measurement<UnitFrequency>
    @Parameter(title: "megahertz", defaultValue: 1.5, defaultUnit: .megahertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megahertz: Measurement<UnitFrequency>
    @Parameter(title: "microhertz", defaultValue: 1.5, defaultUnit: .microhertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microhertz: Measurement<UnitFrequency>
    @Parameter(title: "millihertz", defaultValue: 1.5, defaultUnit: .millihertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_millihertz: Measurement<UnitFrequency>
    @Parameter(title: "nanohertz", defaultValue: 1.5, defaultUnit: .nanohertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nanohertz: Measurement<UnitFrequency>
    @Parameter(title: "terahertz", defaultValue: 1.5, defaultUnit: .terahertz, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_terahertz: Measurement<UnitFrequency>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsFuelEfficiencyProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsFuelEfficiencyProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitFuelEfficiency>
    @Parameter(title: "Optional") var optional: Measurement<UnitFuelEfficiency>?
    @Parameter(title: "List") var list: [Measurement<UnitFuelEfficiency>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .litersPer100Kilometers, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitFuelEfficiency>
    @Parameter(title: "Fixed default", unit: .milesPerImperialGallon) var fixedDefault: Measurement<UnitFuelEfficiency>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitFuelEfficiency>
    @Parameter(title: "litersPer100Kilometers", defaultValue: 1.5, defaultUnit: .litersPer100Kilometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_litersPer100Kilometers: Measurement<UnitFuelEfficiency>
    @Parameter(title: "milesPerGallon", defaultValue: 1.5, defaultUnit: .milesPerGallon, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milesPerGallon: Measurement<UnitFuelEfficiency>
    @Parameter(title: "milesPerImperialGallon", defaultValue: 1.5, defaultUnit: .milesPerImperialGallon, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milesPerImperialGallon: Measurement<UnitFuelEfficiency>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsIlluminanceProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsIlluminanceProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitIlluminance>
    @Parameter(title: "Optional") var optional: Measurement<UnitIlluminance>?
    @Parameter(title: "List") var list: [Measurement<UnitIlluminance>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .lux, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitIlluminance>
    @Parameter(title: "Fixed default", unit: .lux) var fixedDefault: Measurement<UnitIlluminance>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitIlluminance>
    @Parameter(title: "lux", defaultValue: 1.5, defaultUnit: .lux, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_lux: Measurement<UnitIlluminance>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsInformationStorageProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsInformationStorageProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitInformationStorage>
    @Parameter(title: "Optional") var optional: Measurement<UnitInformationStorage>?
    @Parameter(title: "List") var list: [Measurement<UnitInformationStorage>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .bits, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitInformationStorage>
    @Parameter(title: "Fixed default", unit: .zettabytes) var fixedDefault: Measurement<UnitInformationStorage>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitInformationStorage>
    @Parameter(title: "bits", defaultValue: 1.5, defaultUnit: .bits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_bits: Measurement<UnitInformationStorage>
    @Parameter(title: "bytes", defaultValue: 1.5, defaultUnit: .bytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_bytes: Measurement<UnitInformationStorage>
    @Parameter(title: "exabits", defaultValue: 1.5, defaultUnit: .exabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_exabits: Measurement<UnitInformationStorage>
    @Parameter(title: "exabytes", defaultValue: 1.5, defaultUnit: .exabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_exabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "exbibits", defaultValue: 1.5, defaultUnit: .exbibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_exbibits: Measurement<UnitInformationStorage>
    @Parameter(title: "exbibytes", defaultValue: 1.5, defaultUnit: .exbibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_exbibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "gibibits", defaultValue: 1.5, defaultUnit: .gibibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gibibits: Measurement<UnitInformationStorage>
    @Parameter(title: "gibibytes", defaultValue: 1.5, defaultUnit: .gibibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gibibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "gigabits", defaultValue: 1.5, defaultUnit: .gigabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gigabits: Measurement<UnitInformationStorage>
    @Parameter(title: "gigabytes", defaultValue: 1.5, defaultUnit: .gigabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gigabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "kibibits", defaultValue: 1.5, defaultUnit: .kibibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kibibits: Measurement<UnitInformationStorage>
    @Parameter(title: "kibibytes", defaultValue: 1.5, defaultUnit: .kibibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kibibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "kilobits", defaultValue: 1.5, defaultUnit: .kilobits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilobits: Measurement<UnitInformationStorage>
    @Parameter(title: "kilobytes", defaultValue: 1.5, defaultUnit: .kilobytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilobytes: Measurement<UnitInformationStorage>
    @Parameter(title: "mebibits", defaultValue: 1.5, defaultUnit: .mebibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_mebibits: Measurement<UnitInformationStorage>
    @Parameter(title: "mebibytes", defaultValue: 1.5, defaultUnit: .mebibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_mebibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "megabits", defaultValue: 1.5, defaultUnit: .megabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megabits: Measurement<UnitInformationStorage>
    @Parameter(title: "megabytes", defaultValue: 1.5, defaultUnit: .megabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "nibbles", defaultValue: 1.5, defaultUnit: .nibbles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nibbles: Measurement<UnitInformationStorage>
    @Parameter(title: "pebibits", defaultValue: 1.5, defaultUnit: .pebibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_pebibits: Measurement<UnitInformationStorage>
    @Parameter(title: "pebibytes", defaultValue: 1.5, defaultUnit: .pebibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_pebibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "petabits", defaultValue: 1.5, defaultUnit: .petabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_petabits: Measurement<UnitInformationStorage>
    @Parameter(title: "petabytes", defaultValue: 1.5, defaultUnit: .petabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_petabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "tebibits", defaultValue: 1.5, defaultUnit: .tebibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_tebibits: Measurement<UnitInformationStorage>
    @Parameter(title: "tebibytes", defaultValue: 1.5, defaultUnit: .tebibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_tebibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "terabits", defaultValue: 1.5, defaultUnit: .terabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_terabits: Measurement<UnitInformationStorage>
    @Parameter(title: "terabytes", defaultValue: 1.5, defaultUnit: .terabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_terabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "yobibits", defaultValue: 1.5, defaultUnit: .yobibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_yobibits: Measurement<UnitInformationStorage>
    @Parameter(title: "yobibytes", defaultValue: 1.5, defaultUnit: .yobibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_yobibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "yottabits", defaultValue: 1.5, defaultUnit: .yottabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_yottabits: Measurement<UnitInformationStorage>
    @Parameter(title: "yottabytes", defaultValue: 1.5, defaultUnit: .yottabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_yottabytes: Measurement<UnitInformationStorage>
    @Parameter(title: "zebibits", defaultValue: 1.5, defaultUnit: .zebibits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_zebibits: Measurement<UnitInformationStorage>
    @Parameter(title: "zebibytes", defaultValue: 1.5, defaultUnit: .zebibytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_zebibytes: Measurement<UnitInformationStorage>
    @Parameter(title: "zettabits", defaultValue: 1.5, defaultUnit: .zettabits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_zettabits: Measurement<UnitInformationStorage>
    @Parameter(title: "zettabytes", defaultValue: 1.5, defaultUnit: .zettabytes, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_zettabytes: Measurement<UnitInformationStorage>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsLengthProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsLengthProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitLength>
    @Parameter(title: "Optional") var optional: Measurement<UnitLength>?
    @Parameter(title: "List") var list: [Measurement<UnitLength>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .astronomicalUnits, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitLength>
    @Parameter(title: "Fixed default", unit: .yards) var fixedDefault: Measurement<UnitLength>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitLength>
    @Parameter(title: "astronomicalUnits", defaultValue: 1.5, defaultUnit: .astronomicalUnits, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_astronomicalUnits: Measurement<UnitLength>
    @Parameter(title: "centimeters", defaultValue: 1.5, defaultUnit: .centimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_centimeters: Measurement<UnitLength>
    @Parameter(title: "decameters", defaultValue: 1.5, defaultUnit: .decameters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_decameters: Measurement<UnitLength>
    @Parameter(title: "decimeters", defaultValue: 1.5, defaultUnit: .decimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_decimeters: Measurement<UnitLength>
    @Parameter(title: "fathoms", defaultValue: 1.5, defaultUnit: .fathoms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_fathoms: Measurement<UnitLength>
    @Parameter(title: "feet", defaultValue: 1.5, defaultUnit: .feet, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_feet: Measurement<UnitLength>
    @Parameter(title: "furlongs", defaultValue: 1.5, defaultUnit: .furlongs, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_furlongs: Measurement<UnitLength>
    @Parameter(title: "hectometers", defaultValue: 1.5, defaultUnit: .hectometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_hectometers: Measurement<UnitLength>
    @Parameter(title: "inches", defaultValue: 1.5, defaultUnit: .inches, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_inches: Measurement<UnitLength>
    @Parameter(title: "kilometers", defaultValue: 1.5, defaultUnit: .kilometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilometers: Measurement<UnitLength>
    @Parameter(title: "lightyears", defaultValue: 1.5, defaultUnit: .lightyears, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_lightyears: Measurement<UnitLength>
    @Parameter(title: "megameters", defaultValue: 1.5, defaultUnit: .megameters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megameters: Measurement<UnitLength>
    @Parameter(title: "meters", defaultValue: 1.5, defaultUnit: .meters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_meters: Measurement<UnitLength>
    @Parameter(title: "micrometers", defaultValue: 1.5, defaultUnit: .micrometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_micrometers: Measurement<UnitLength>
    @Parameter(title: "miles", defaultValue: 1.5, defaultUnit: .miles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_miles: Measurement<UnitLength>
    @Parameter(title: "millimeters", defaultValue: 1.5, defaultUnit: .millimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_millimeters: Measurement<UnitLength>
    @Parameter(title: "nanometers", defaultValue: 1.5, defaultUnit: .nanometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nanometers: Measurement<UnitLength>
    @Parameter(title: "nauticalMiles", defaultValue: 1.5, defaultUnit: .nauticalMiles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nauticalMiles: Measurement<UnitLength>
    @Parameter(title: "parsecs", defaultValue: 1.5, defaultUnit: .parsecs, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_parsecs: Measurement<UnitLength>
    @Parameter(title: "picometers", defaultValue: 1.5, defaultUnit: .picometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_picometers: Measurement<UnitLength>
    @Parameter(title: "scandinavianMiles", defaultValue: 1.5, defaultUnit: .scandinavianMiles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_scandinavianMiles: Measurement<UnitLength>
    @Parameter(title: "yards", defaultValue: 1.5, defaultUnit: .yards, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_yards: Measurement<UnitLength>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsMassProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsMassProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitMass>
    @Parameter(title: "Optional") var optional: Measurement<UnitMass>?
    @Parameter(title: "List") var list: [Measurement<UnitMass>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .carats, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitMass>
    @Parameter(title: "Fixed default", unit: .stones) var fixedDefault: Measurement<UnitMass>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitMass>
    @Parameter(title: "carats", defaultValue: 1.5, defaultUnit: .carats, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_carats: Measurement<UnitMass>
    @Parameter(title: "centigrams", defaultValue: 1.5, defaultUnit: .centigrams, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_centigrams: Measurement<UnitMass>
    @Parameter(title: "decigrams", defaultValue: 1.5, defaultUnit: .decigrams, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_decigrams: Measurement<UnitMass>
    @Parameter(title: "grams", defaultValue: 1.5, defaultUnit: .grams, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_grams: Measurement<UnitMass>
    @Parameter(title: "kilograms", defaultValue: 1.5, defaultUnit: .kilograms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilograms: Measurement<UnitMass>
    @Parameter(title: "metricTons", defaultValue: 1.5, defaultUnit: .metricTons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_metricTons: Measurement<UnitMass>
    @Parameter(title: "micrograms", defaultValue: 1.5, defaultUnit: .micrograms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_micrograms: Measurement<UnitMass>
    @Parameter(title: "milligrams", defaultValue: 1.5, defaultUnit: .milligrams, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milligrams: Measurement<UnitMass>
    @Parameter(title: "nanograms", defaultValue: 1.5, defaultUnit: .nanograms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nanograms: Measurement<UnitMass>
    @Parameter(title: "ounces", defaultValue: 1.5, defaultUnit: .ounces, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_ounces: Measurement<UnitMass>
    @Parameter(title: "ouncesTroy", defaultValue: 1.5, defaultUnit: .ouncesTroy, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_ouncesTroy: Measurement<UnitMass>
    @Parameter(title: "picograms", defaultValue: 1.5, defaultUnit: .picograms, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_picograms: Measurement<UnitMass>
    @Parameter(title: "pounds", defaultValue: 1.5, defaultUnit: .pounds, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_pounds: Measurement<UnitMass>
    @Parameter(title: "shortTons", defaultValue: 1.5, defaultUnit: .shortTons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_shortTons: Measurement<UnitMass>
    @Parameter(title: "slugs", defaultValue: 1.5, defaultUnit: .slugs, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_slugs: Measurement<UnitMass>
    @Parameter(title: "stones", defaultValue: 1.5, defaultUnit: .stones, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_stones: Measurement<UnitMass>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsPowerProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsPowerProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitPower>
    @Parameter(title: "Optional") var optional: Measurement<UnitPower>?
    @Parameter(title: "List") var list: [Measurement<UnitPower>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .femtowatts, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitPower>
    @Parameter(title: "Fixed default", unit: .watts) var fixedDefault: Measurement<UnitPower>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitPower>
    @Parameter(title: "femtowatts", defaultValue: 1.5, defaultUnit: .femtowatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_femtowatts: Measurement<UnitPower>
    @Parameter(title: "gigawatts", defaultValue: 1.5, defaultUnit: .gigawatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gigawatts: Measurement<UnitPower>
    @Parameter(title: "horsepower", defaultValue: 1.5, defaultUnit: .horsepower, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_horsepower: Measurement<UnitPower>
    @Parameter(title: "kilowatts", defaultValue: 1.5, defaultUnit: .kilowatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilowatts: Measurement<UnitPower>
    @Parameter(title: "megawatts", defaultValue: 1.5, defaultUnit: .megawatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megawatts: Measurement<UnitPower>
    @Parameter(title: "microwatts", defaultValue: 1.5, defaultUnit: .microwatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_microwatts: Measurement<UnitPower>
    @Parameter(title: "milliwatts", defaultValue: 1.5, defaultUnit: .milliwatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliwatts: Measurement<UnitPower>
    @Parameter(title: "nanowatts", defaultValue: 1.5, defaultUnit: .nanowatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_nanowatts: Measurement<UnitPower>
    @Parameter(title: "picowatts", defaultValue: 1.5, defaultUnit: .picowatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_picowatts: Measurement<UnitPower>
    @Parameter(title: "terawatts", defaultValue: 1.5, defaultUnit: .terawatts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_terawatts: Measurement<UnitPower>
    @Parameter(title: "watts", defaultValue: 1.5, defaultUnit: .watts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_watts: Measurement<UnitPower>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsPressureProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsPressureProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitPressure>
    @Parameter(title: "Optional") var optional: Measurement<UnitPressure>?
    @Parameter(title: "List") var list: [Measurement<UnitPressure>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .bars, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitPressure>
    @Parameter(title: "Fixed default", unit: .poundsForcePerSquareInch) var fixedDefault: Measurement<UnitPressure>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitPressure>
    @Parameter(title: "bars", defaultValue: 1.5, defaultUnit: .bars, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_bars: Measurement<UnitPressure>
    @Parameter(title: "gigapascals", defaultValue: 1.5, defaultUnit: .gigapascals, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gigapascals: Measurement<UnitPressure>
    @Parameter(title: "hectopascals", defaultValue: 1.5, defaultUnit: .hectopascals, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_hectopascals: Measurement<UnitPressure>
    @Parameter(title: "inchesOfMercury", defaultValue: 1.5, defaultUnit: .inchesOfMercury, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_inchesOfMercury: Measurement<UnitPressure>
    @Parameter(title: "kilopascals", defaultValue: 1.5, defaultUnit: .kilopascals, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilopascals: Measurement<UnitPressure>
    @Parameter(title: "megapascals", defaultValue: 1.5, defaultUnit: .megapascals, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megapascals: Measurement<UnitPressure>
    @Parameter(title: "millibars", defaultValue: 1.5, defaultUnit: .millibars, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_millibars: Measurement<UnitPressure>
    @Parameter(title: "millimetersOfMercury", defaultValue: 1.5, defaultUnit: .millimetersOfMercury, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_millimetersOfMercury: Measurement<UnitPressure>
    @Parameter(title: "newtonsPerMetersSquared", defaultValue: 1.5, defaultUnit: .newtonsPerMetersSquared, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_newtonsPerMetersSquared: Measurement<UnitPressure>
    @Parameter(title: "poundsForcePerSquareInch", defaultValue: 1.5, defaultUnit: .poundsForcePerSquareInch, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_poundsForcePerSquareInch: Measurement<UnitPressure>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsSpeedProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsSpeedProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitSpeed>
    @Parameter(title: "Optional") var optional: Measurement<UnitSpeed>?
    @Parameter(title: "List") var list: [Measurement<UnitSpeed>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .kilometersPerHour, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitSpeed>
    @Parameter(title: "Fixed default", unit: .milesPerHour) var fixedDefault: Measurement<UnitSpeed>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitSpeed>
    @Parameter(title: "kilometersPerHour", defaultValue: 1.5, defaultUnit: .kilometersPerHour, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kilometersPerHour: Measurement<UnitSpeed>
    @Parameter(title: "knots", defaultValue: 1.5, defaultUnit: .knots, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_knots: Measurement<UnitSpeed>
    @Parameter(title: "metersPerSecond", defaultValue: 1.5, defaultUnit: .metersPerSecond, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_metersPerSecond: Measurement<UnitSpeed>
    @Parameter(title: "milesPerHour", defaultValue: 1.5, defaultUnit: .milesPerHour, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milesPerHour: Measurement<UnitSpeed>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsTemperatureProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsTemperatureProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitTemperature>
    @Parameter(title: "Optional") var optional: Measurement<UnitTemperature>?
    @Parameter(title: "List") var list: [Measurement<UnitTemperature>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .celsius, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitTemperature>
    @Parameter(title: "Fixed default", unit: .kelvin) var fixedDefault: Measurement<UnitTemperature>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitTemperature>
    @Parameter(title: "celsius", defaultValue: 1.5, defaultUnit: .celsius, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_celsius: Measurement<UnitTemperature>
    @Parameter(title: "fahrenheit", defaultValue: 1.5, defaultUnit: .fahrenheit, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_fahrenheit: Measurement<UnitTemperature>
    @Parameter(title: "kelvin", defaultValue: 1.5, defaultUnit: .kelvin, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kelvin: Measurement<UnitTemperature>
    func perform() async throws -> some IntentResult { .result() }
}

struct UnitsVolumeProbe: AppIntent {
    static let title: LocalizedStringResource = "UnitsVolumeProbe"
    @Parameter(title: "Plain") var plain: Measurement<UnitVolume>
    @Parameter(title: "Optional") var optional: Measurement<UnitVolume>?
    @Parameter(title: "List") var list: [Measurement<UnitVolume>]
    @Parameter(title: "Fixed", defaultValue: 2.5, unit: .acreFeet, unitAdjustForLocale: true, supportsNegativeNumbers: false) var fixed: Measurement<UnitVolume>
    @Parameter(title: "Fixed default", unit: .teaspoons) var fixedDefault: Measurement<UnitVolume>
    @Parameter(title: "Neutral", defaultValue: -1, defaultUnit: nil) var neutral: Measurement<UnitVolume>
    @Parameter(title: "acreFeet", defaultValue: 1.5, defaultUnit: .acreFeet, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_acreFeet: Measurement<UnitVolume>
    @Parameter(title: "bushels", defaultValue: 1.5, defaultUnit: .bushels, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_bushels: Measurement<UnitVolume>
    @Parameter(title: "centiliters", defaultValue: 1.5, defaultUnit: .centiliters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_centiliters: Measurement<UnitVolume>
    @Parameter(title: "cubicCentimeters", defaultValue: 1.5, defaultUnit: .cubicCentimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicCentimeters: Measurement<UnitVolume>
    @Parameter(title: "cubicDecimeters", defaultValue: 1.5, defaultUnit: .cubicDecimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicDecimeters: Measurement<UnitVolume>
    @Parameter(title: "cubicFeet", defaultValue: 1.5, defaultUnit: .cubicFeet, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicFeet: Measurement<UnitVolume>
    @Parameter(title: "cubicInches", defaultValue: 1.5, defaultUnit: .cubicInches, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicInches: Measurement<UnitVolume>
    @Parameter(title: "cubicKilometers", defaultValue: 1.5, defaultUnit: .cubicKilometers, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicKilometers: Measurement<UnitVolume>
    @Parameter(title: "cubicMeters", defaultValue: 1.5, defaultUnit: .cubicMeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicMeters: Measurement<UnitVolume>
    @Parameter(title: "cubicMiles", defaultValue: 1.5, defaultUnit: .cubicMiles, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicMiles: Measurement<UnitVolume>
    @Parameter(title: "cubicMillimeters", defaultValue: 1.5, defaultUnit: .cubicMillimeters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicMillimeters: Measurement<UnitVolume>
    @Parameter(title: "cubicYards", defaultValue: 1.5, defaultUnit: .cubicYards, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cubicYards: Measurement<UnitVolume>
    @Parameter(title: "cups", defaultValue: 1.5, defaultUnit: .cups, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_cups: Measurement<UnitVolume>
    @Parameter(title: "deciliters", defaultValue: 1.5, defaultUnit: .deciliters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_deciliters: Measurement<UnitVolume>
    @Parameter(title: "fluidOunces", defaultValue: 1.5, defaultUnit: .fluidOunces, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_fluidOunces: Measurement<UnitVolume>
    @Parameter(title: "gallons", defaultValue: 1.5, defaultUnit: .gallons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_gallons: Measurement<UnitVolume>
    @Parameter(title: "imperialFluidOunces", defaultValue: 1.5, defaultUnit: .imperialFluidOunces, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialFluidOunces: Measurement<UnitVolume>
    @Parameter(title: "imperialGallons", defaultValue: 1.5, defaultUnit: .imperialGallons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialGallons: Measurement<UnitVolume>
    @Parameter(title: "imperialPints", defaultValue: 1.5, defaultUnit: .imperialPints, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialPints: Measurement<UnitVolume>
    @Parameter(title: "imperialQuarts", defaultValue: 1.5, defaultUnit: .imperialQuarts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialQuarts: Measurement<UnitVolume>
    @Parameter(title: "imperialTablespoons", defaultValue: 1.5, defaultUnit: .imperialTablespoons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialTablespoons: Measurement<UnitVolume>
    @Parameter(title: "imperialTeaspoons", defaultValue: 1.5, defaultUnit: .imperialTeaspoons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_imperialTeaspoons: Measurement<UnitVolume>
    @Parameter(title: "kiloliters", defaultValue: 1.5, defaultUnit: .kiloliters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_kiloliters: Measurement<UnitVolume>
    @Parameter(title: "liters", defaultValue: 1.5, defaultUnit: .liters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_liters: Measurement<UnitVolume>
    @Parameter(title: "megaliters", defaultValue: 1.5, defaultUnit: .megaliters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_megaliters: Measurement<UnitVolume>
    @Parameter(title: "metricCups", defaultValue: 1.5, defaultUnit: .metricCups, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_metricCups: Measurement<UnitVolume>
    @Parameter(title: "milliliters", defaultValue: 1.5, defaultUnit: .milliliters, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_milliliters: Measurement<UnitVolume>
    @Parameter(title: "pints", defaultValue: 1.5, defaultUnit: .pints, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_pints: Measurement<UnitVolume>
    @Parameter(title: "quarts", defaultValue: 1.5, defaultUnit: .quarts, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_quarts: Measurement<UnitVolume>
    @Parameter(title: "tablespoons", defaultValue: 1.5, defaultUnit: .tablespoons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_tablespoons: Measurement<UnitVolume>
    @Parameter(title: "teaspoons", defaultValue: 1.5, defaultUnit: .teaspoons, defaultUnitAdjustForLocale: true, supportsNegativeNumbers: false) var u_teaspoons: Measurement<UnitVolume>
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 26.4, *)
struct DurationValueProbe: AppIntent {
    static let title: LocalizedStringResource = "DurationValueProbe"
    @Parameter(title: "Plain") var plain: Duration
    @Parameter(title: "Optional") var optional: Duration?
    @Parameter(title: "List") var list: [Duration]
    @Parameter(title: "Default", default: .seconds(90)) var withDefault: Duration
    @Parameter(title: "hours", defaultUnit: .hours) var u_hours: Duration
    @Parameter(title: "microseconds", defaultUnit: .microseconds) var u_microseconds: Duration
    @Parameter(title: "milliseconds", defaultUnit: .milliseconds) var u_milliseconds: Duration
    @Parameter(title: "minutes", defaultUnit: .minutes) var u_minutes: Duration
    @Parameter(title: "nanoseconds", defaultUnit: .nanoseconds) var u_nanoseconds: Duration
    @Parameter(title: "picoseconds", defaultUnit: .picoseconds) var u_picoseconds: Duration
    @Parameter(title: "seconds", defaultUnit: .seconds) var u_seconds: Duration
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct NumberOptionsProbe: AppIntent {
    static let title: LocalizedStringResource = "NumberOptionsProbe"
    @Parameter(title: "Stepper", controlStyle: .stepper) var stepper: Int
    @Parameter(title: "Field", controlStyle: .field) var field: Int
    @Parameter(title: "Range", default: 3, inclusiveRange: (-5, 5)) var range: Int
    @Parameter(title: "Double stepper", controlStyle: .stepper) var doubleStepper: Double
    @Parameter(title: "Double field", controlStyle: .field) var doubleField: Double
    @Parameter(title: "Double slider", controlStyle: .slider, inclusiveRange: (0.5, 9.5)) var doubleSlider: Double
    @Parameter(title: "Double range", default: 1.25, inclusiveRange: (-2.5, 2.5)) var doubleRange: Double
    @Parameter(title: "Optional range", inclusiveRange: (1, 3)) var optionalRange: Int?
    func perform() async throws -> some IntentResult { .result() }
}

struct CurrencyOptionsProbe: AppIntent {
    static let title: LocalizedStringResource = "CurrencyOptionsProbe"
    @Parameter(title: "Plain") var plain: IntentCurrencyAmount
    @Parameter(title: "Optional") var optional: IntentCurrencyAmount?
    @Parameter(title: "List") var list: [IntentCurrencyAmount]
    @Parameter(title: "Codes", currencyCodes: ["USD", "EUR"]) var codes: IntentCurrencyAmount
    @Parameter(title: "Range", currencyCodes: ["UAH"], inclusiveRange: (1, 100)) var range: IntentCurrencyAmount
    @Parameter(title: "Payment") var payment: IntentPaymentMethod
    @Parameter(title: "Payment list") var payments: [IntentPaymentMethod]?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct DateOptionsProbe: AppIntent {
    static let title: LocalizedStringResource = "DateOptionsProbe"
    @Parameter(title: "Date", kind: .date) var date: Date
    @Parameter(title: "Time", kind: .time) var time: Date
    @Parameter(title: "Date time", kind: .dateTime) var dateTime: Date
    @Parameter(title: "Components date", kind: .date) var componentsDate: DateComponents
    @Parameter(title: "Components time", kind: .time) var componentsTime: DateComponents?
    @Parameter(title: "Components date time", kind: .dateTime) var componentsDateTime: DateComponents
    @Parameter(title: "Rule") var rule: Calendar.RecurrenceRule
    func perform() async throws -> some IntentResult { .result() }
}

struct PersonOptionsProbe: AppIntent {
    static let title: LocalizedStringResource = "PersonOptionsProbe"
    @Parameter(title: "Plain") var plain: IntentPerson
    @Parameter(title: "Contact", mode: .contact) var contact: IntentPerson
    @Parameter(title: "Email", mode: .email) var email: IntentPerson
    @Parameter(title: "Phone", mode: .phone) var phone: IntentPerson?
    @Parameter(title: "Either", mode: .emailOrPhone) var either: IntentPerson
    @Parameter(title: "People", mode: .email) var people: [IntentPerson]
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 26.0, *)
struct PersonNameProbe: AppIntent {
    static let title: LocalizedStringResource = "PersonNameProbe"
    @Parameter(title: "Name") var name: PersonNameComponents
    @Parameter(title: "Names") var names: [PersonNameComponents]?
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct MiscOptionsProbe: AppIntent {
    static let title: LocalizedStringResource = "MiscOptionsProbe"
    @Parameter(title: "Switch", displayName: .init(true: "On", false: "Off")) var toggle: Bool
    @Parameter(title: "Switch default", default: true, displayName: .init(true: "Yes", false: "No")) var toggleDefault: Bool
    @Parameter(title: "Name", displayStyle: .name) var place: CLPlacemark
    @Parameter(title: "Address", displayStyle: .address) var address: CLPlacemark?
    @Parameter(title: "City", displayStyle: .city) var city: CLPlacemark
    @Parameter(title: "Plain place") var plainPlace: CLPlacemark
    @Parameter(title: "Types", supportedTypeIdentifiers: ["public.image", "com.adobe.pdf"]) var typed: IntentFile
    @Parameter(title: "Default types") var anyFile: IntentFile
    @Parameter(title: "Text") var text: AttributedString
    func perform() async throws -> some IntentResult { .result() }
}

struct MeasurementVariantsProbe: AppIntent {
    static let title: LocalizedStringResource = "MeasurementVariantsProbe"
    @Parameter(title: "Negative", supportsNegativeNumbers: true) var negative: Measurement<UnitLength>
    @Parameter(title: "Not adjusted", defaultUnit: .meters, defaultUnitAdjustForLocale: false) var notAdjusted: Measurement<UnitLength>
    @Parameter(title: "Fixed not adjusted", unit: .meters, unitAdjustForLocale: false, supportsNegativeNumbers: true) var fixedNotAdjusted: Measurement<UnitLength>?
    @Parameter(title: "Integral", defaultValue: 3, unit: .kilograms) var integral: Measurement<UnitMass>
    @Parameter(title: "Integral double", default: 3.0) var integralDouble: Double
    @Parameter(title: "Fraction", default: 0.1) var fraction: Double
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 26.4, *)
struct DurationDefaultsProbe: AppIntent {
    static let title: LocalizedStringResource = "DurationDefaultsProbe"
    @Parameter(title: "Millis", default: .milliseconds(250)) var millis: Duration
    @Parameter(title: "Micros", default: .microseconds(7)) var micros: Duration
    @Parameter(title: "Nanos", default: .nanoseconds(3)) var nanos: Duration
    @Parameter(title: "Fractional seconds", default: .seconds(1.5), defaultUnit: .minutes) var fractional: Duration?
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct CurrencyDefaultsProbe: AppIntent {
    static let title: LocalizedStringResource = "CurrencyDefaultsProbe"
    @Parameter(title: "Default", default: IntentCurrencyAmount(amount: 12, currencyCode: "USD"), currencyCodes: ["USD"]) var amount: IntentCurrencyAmount
    @Parameter(title: "Decimal range", inclusiveRange: (0.5, 99.5)) var decimalRange: IntentCurrencyAmount
    func perform() async throws -> some IntentResult { .result() }
}
