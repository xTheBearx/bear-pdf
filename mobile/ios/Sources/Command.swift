// Convert a message from the bundled reader into a Rust request and a reply.
import Foundation

final class Command {
    let id: Int
    let operation: String
    let name: String
    private let fields: [String: Any]

    init?(_ body: Any) {
        guard let text = body as? String else { return nil }
        let bytes = Data(text.utf8)
        guard let values = try? JSONSerialization.jsonObject(with: bytes),
              let fields = values as? [String: Any],
              let id = fields["id"] as? Int,
              let operation = fields["op"] as? String else { return nil }
        self.id = id
        self.operation = operation
        self.name = fields["name"] as? String ?? "Document copy.pdf"
        self.fields = fields
    }

    var allowed: Bool {
        fields["path"] == nil && !["saved", "recovered"].contains(operation)
    }

    func run(path: String = "", filename: String? = nil) throws -> String {
        var request = fields
        if let filename { request["name"] = filename }
        let bytes = try JSONSerialization.data(withJSONObject: request)
        return Self.dispatch(String(decoding: bytes, as: UTF8.self), path: path)
    }

    static func saved() -> String {
        dispatch(#"{"op":"saved"}"#, path: "")
    }

    private static func dispatch(_ request: String, path: String) -> String {
        guard let reply = bear_dispatch(request, path) else { return failure }
        defer { bear_free(reply) }
        return String(validatingUTF8: reply) ?? failure
    }

    static func succeeded(_ reply: String) -> Bool {
        let response = try? JSONSerialization.jsonObject(with: Data(reply.utf8))
        return (response as? [String: Any])?["ok"] as? Bool == true
    }

    static let cancelled = #"{"ok":false,"cancelled":true}"#
    static let failure =
        #"{"ok":false,"error":"Try the action again."}"#
    static let oversized =
        #"{"ok":false,"error":"Choose a PDF of 32 MiB or less."}"#
}
