import KitCore

public enum AppOnly {
    public static func mark() { CoreMarks.shared.names.append("AppOnly") }
}
