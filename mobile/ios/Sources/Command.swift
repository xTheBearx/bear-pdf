// Bound both sides of the bridge and keep file paths under native control.
import Darwin
import Foundation

final class Command {
    static let requestLimit = 256 * 1024
    static let replyLimit = 16 * 1024 * 1024
    let id: Int
    let operation: String
    let name: String
    private let fields: [String: Any]

    init?(_ body: Any) {
        guard let text = body as? String,
              text.utf8.count <= Self.requestLimit else { return nil }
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

    var incoming: String? { fields["incoming"] as? String }

    var allowed: Bool {
        if fields["incoming"] != nil || operation == "decline" {
            guard ["open", "decline"].contains(operation),
                  let incoming, UUID(uuidString: incoming) != nil else {
                return false
            }
        }
        return fields["path"] == nil
            && !["saved", "recovered"].contains(operation)
    }

    // os/proc.h returns size_t. Sample again at every admission check.
    static var availableMemory: Int {
        Int(clamping: os_proc_available_memory())
    }

    // This is an admission check. The OS can change the limit at any time.
    // Keep small operations available so a user can still save or close.
    static func hasRoom(for operation: String, available: Int) -> Bool {
        switch operation {
        case "start", "close", "discard", "save", "saved", "state", "displayed":
            return true
        default:
            return available >= 128 * 1024 * 1024
        }
    }

    func run(
        _ ticket: WorkerGate.Ticket, path: String = "", filename: String? = nil
    ) throws -> String {
        var request = fields
        request.removeValue(forKey: "incoming")
        if let filename { request["name"] = filename }
        let bytes = try JSONSerialization.data(withJSONObject: request)
        guard bytes.count <= Self.requestLimit else { return Self.failure }
        try ticket.checkTime()
        let free = Self.availableMemory
        guard Self.hasRoom(for: operation, available: free) else {
            return Self.memory
        }
        return Self.dispatch(String(decoding: bytes, as: UTF8.self), path: path)
    }

    static func saved() -> String {
        dispatch(#"{"op":"saved"}"#, path: "")
    }

    private static func dispatch(_ request: String, path: String) -> String {
        guard let reply = bear_dispatch(request, path) else { return failure }
        defer { bear_free(reply) }
        return boundedReply(reply, available: availableMemory)
    }

    static func boundedReply(
        _ pointer: UnsafePointer<CChar>, available: Int
    ) -> String {
        let count = strnlen(pointer, replyLimit + 1)
        guard count <= replyLimit else { return replyTooLarge }
        // Leave space for the Swift string, WebKit copy and decoded result.
        guard count <= 65536 || available >= count * 4 else {
            return replyTooLarge
        }
        return String(validatingUTF8: pointer) ?? failure
    }

    private static func metadata(_ reply: String) -> [String: Any]? {
        guard reply.utf8.count <= 65536 else { return nil }
        let object = try? JSONSerialization.jsonObject(with: Data(reply.utf8))
        return object as? [String: Any]
    }

    static func succeeded(_ reply: String) -> Bool {
        metadata(reply)?["ok"] as? Bool == true
    }

    static func requiresSync(_ reply: String) -> Bool {
        guard let fields = metadata(reply) else { return false }
        return fields["timeout"] as? Bool == true
            || fields["workerLost"] as? Bool == true
    }

    static let cancelled = #"{"ok":false,"cancelled":true}"#
    static let failure =
        #"{"ok":false,"error":"Try the action again."}"#
    static let oversized =
        #"{"ok":false,"error":"Choose a PDF of 32 MiB or less."}"#
    static let providerError =
        #"{"ok":false,"error":"Check access in Files or choose a local copy."}"#
    static let incomplete =
        #"{"ok":false,"error":"Download the PDF in Files and try again."}"#
    static let busy =
        #"{"ok":false,"error":"Finish the current action first."}"#
    static let interrupted =
        #"{"ok":false,"workerLost":true,"error":"The reader restarted."}"#
    static let timeout =
        #"{"ok":false,"timeout":true,"error":"The action took too long."}"#
    static let waitForWorker =
        #"{"ok":false,"timeout":true,"error":"The reader is still busy."}"#
    static let memory =
        #"{"ok":false,"error":"Memory is low. Save a copy before continuing."}"#
    static let replyTooLarge =
        #"{"ok":false,"workerLost":true,"error":"This reply is too large."}"#
}
