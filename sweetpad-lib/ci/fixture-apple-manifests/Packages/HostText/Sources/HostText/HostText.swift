#if os(Linux)
import LinuxText

public let hostText = linuxText
#else
public let hostText = "generated on a Mac"
#endif
