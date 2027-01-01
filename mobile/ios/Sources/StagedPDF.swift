// Stage a single import or export privately and bound reads from providers.
import Foundation

enum FileIssue: Error {
    case unsupported, oversized, expired, incomplete
}

final class StagedPDF {
    static let limit = 32 * 1024 * 1024
    private static var root: URL {
        FileManager.default.temporaryDirectory.appendingPathComponent(
            "BearPDFTransfers", isDirectory: true
        )
    }

    static func clearInterruptedTransfers() {
        try? FileManager.default.removeItem(at: root)
    }

    static func recoveryDirectory() throws -> URL {
        var url = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask,
            appropriateFor: nil, create: true
        ).appendingPathComponent("BearPDF", isDirectory: true)
        try FileManager.default.createDirectory(
            at: url, withIntermediateDirectories: true
        )
        var settings = URLResourceValues()
        settings.isExcludedFromBackup = true
        try url.setResourceValues(settings)
        return url
    }

    private let directory: URL
    let file: URL

    init(name: String) throws {
        let folder = Self.root.appendingPathComponent(
            UUID().uuidString, isDirectory: true
        )
        directory = folder
        file = folder.appendingPathComponent(Self.filename(name))
        try FileManager.default.createDirectory(
            at: directory, withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.complete]
        )
    }

    deinit {
        try? FileManager.default.removeItem(at: directory)
    }

    private static func filename(_ proposed: String) -> String {
        let forbidden = CharacterSet(charactersIn: "/:\\")
            .union(.controlCharacters)
        guard !proposed.hasPrefix("."), proposed.utf8.count <= 220,
              proposed.rangeOfCharacter(from: forbidden) == nil,
              proposed.lowercased().hasSuffix(".pdf") else {
            return "Document copy.pdf"
        }
        return proposed
    }

    func importFile(
        _ url: URL, ticket: WorkerGate.Ticket? = nil,
        external: Bool = false
    ) throws {
        try ticket?.checkTime()
        guard url.isFileURL else { throw FileIssue.unsupported }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        // Files grants scoped access. Apps using the legacy copy handoff
        // supply a file in Documents/Inbox, which is already in our sandbox.
        if external && !scoped && !Self.fromInbox(url) {
            throw FileIssue.unsupported
        }
        var coordinationError: NSError?
        var result: Result<Void, Error> = .failure(FileIssue.unsupported)
        let coordinator = ticket?.coordinator
            ?? NSFileCoordinator(filePresenter: nil)
        coordinator.coordinate(
            readingItemAt: url, options: .withoutChanges,
            error: &coordinationError
        ) { source in
            result = Result { try self.copyContents(source, ticket) }
        }
        if let error = coordinationError { throw error }
        try result.get()
    }

    static func fromInbox(_ file: URL) -> Bool {
        guard let documents = FileManager.default.urls(
            for: .documentDirectory, in: .userDomainMask
        ).first else { return false }
        let inbox = documents.appendingPathComponent("Inbox", isDirectory: true)
        let parent = file.resolvingSymlinksInPath().deletingLastPathComponent()
        return parent.path == inbox.resolvingSymlinksInPath().path
    }

    private func size(_ source: URL) throws -> Int? {
        let details = try source.resourceValues(forKeys: [
            .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey
        ])
        guard details.isRegularFile == true,
              details.isSymbolicLink != true else {
            throw FileIssue.unsupported
        }
        guard (details.fileSize ?? 0) <= Self.limit else {
            throw FileIssue.oversized
        }
        return details.fileSize
    }

    func validateExport() throws {
        guard let count = try size(file), count > 0 else {
            throw FileIssue.unsupported
        }
    }

    private func copyContents(
        _ source: URL, _ ticket: WorkerGate.Ticket?
    ) throws {
        try ticket?.checkTime()
        let expected = try size(source)
        guard expected != 0 else { throw FileIssue.incomplete }
        let reader = try FileHandle(forReadingFrom: source)
        defer { try? reader.close() }
        try Data().write(
            to: file, options: [.withoutOverwriting, .completeFileProtection]
        )
        let writer = try FileHandle(forWritingTo: file)
        var complete = false
        defer {
            if !complete {
                try? writer.close()
                try? FileManager.default.removeItem(at: file)
            }
        }
        var remaining = Self.limit
        while let chunk = try reader.read(upToCount: min(remaining + 1, 65536)),
              !chunk.isEmpty {
            try ticket?.checkTime()
            guard chunk.count <= remaining else { throw FileIssue.oversized }
            try writer.write(contentsOf: chunk)
            remaining -= chunk.count
        }
        try ticket?.checkTime()
        let count = Self.limit - remaining
        try Self.verifyImport(expected: expected, actual: count)
        try writer.close()
        complete = true
    }

    // A provider can report EOF early when an offline download is interrupted.
    static func verifyImport(expected: Int?, actual: Int) throws {
        guard actual > 0, expected == nil || expected == actual else {
            throw FileIssue.incomplete
        }
    }
}
