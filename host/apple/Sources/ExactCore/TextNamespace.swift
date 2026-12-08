// Identity namespaces of the text engines (`TextEngine.namespace`).
import Foundation

/// A process-wide serial. An engine that replaces another (a plan's commit)
/// never takes a namespace its predecessor had, so a namespace alone names
/// the engine, font catalog and line scale a layout or its pixels came from.
package enum TextNamespace {
    /// The painter takes one on main, the measurer on the owner thread.
    private static let lock = NSLock()
    nonisolated(unsafe) private static var last = 0

    package static func next() -> Int {
        lock.lock(); defer { lock.unlock() }
        last += 1
        return last
    }
}
