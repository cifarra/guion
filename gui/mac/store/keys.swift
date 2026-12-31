// keys pid key...: types into that process only. A key is a letter, enter,
// esc, or cmd+letter.
import CoreGraphics
import Foundation
let codes: [String: CGKeyCode] = ["a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "o": 31, "u": 32, "i": 34, "p": 35, "enter": 36, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46, "esc": 53]
for key in CommandLine.arguments.dropFirst(2) {
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: nil, virtualKey: codes[key.replacingOccurrences(of: "cmd+", with: "")]!, keyDown: down)!
        e.flags = key.hasPrefix("cmd+") ? .maskCommand : []
        e.postToPid(pid_t(CommandLine.arguments[1])!)
    }
}
usleep(300_000)
