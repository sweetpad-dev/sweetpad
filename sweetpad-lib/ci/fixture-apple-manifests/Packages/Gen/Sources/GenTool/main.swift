import Foundation
import HostText

try "let generatedGreeting = \"\(hostText)\"\n"
    .write(toFile: CommandLine.arguments[1], atomically: true, encoding: .utf8)
