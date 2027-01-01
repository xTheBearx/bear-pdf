// Give an in-flight edit time to finish writing its private recovery copy.
import UIKit

@MainActor
final class EditLease {
    private var identifier: UIBackgroundTaskIdentifier = .invalid

    nonisolated static func needsTime(_ operation: String) -> Bool {
        switch operation {
        case "rotate", "delete", "move", "fill", "mark", "undo", "redo":
            return true
        default:
            return false
        }
    }

    init(operation: String) {
        guard Self.needsTime(operation) else { return }
        identifier = UIApplication.shared.beginBackgroundTask(
            withName: "Save Bear PDF recovery copy"
        ) { [weak self] in
            self?.end()
        }
    }

    // Expiration and worker completion both end the same request on main.
    func end() {
        guard identifier != .invalid else { return }
        let expired = identifier
        identifier = .invalid
        UIApplication.shared.endBackgroundTask(expired)
    }
}
