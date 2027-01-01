// Keep a single document offered by Files until the reader can switch safely.
import Foundation

struct IncomingPDF {
    private(set) var token: String?
    private var source: URL?

    // Only UIKit supplies URLs. A decline or late reply for an earlier offer
    // must never consume its replacement. The browser receives only the token.
    @discardableResult
    mutating func offer(_ url: URL) -> Bool {
        guard url.isFileURL, (url.host ?? "").isEmpty,
              url.path.hasPrefix("/"), url.pathExtension.lowercased() == "pdf",
              !url.hasDirectoryPath else { return false }
        token = UUID().uuidString
        source = url
        return true
    }

    mutating func consume(_ requested: String?) -> URL? {
        guard let token, token == requested else { return nil }
        defer {
            self.token = nil
            source = nil
        }
        return source
    }
}
