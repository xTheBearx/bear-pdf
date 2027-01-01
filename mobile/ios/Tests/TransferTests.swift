// Check the file and reply boundaries used by the native Files picker.
import XCTest
@testable import BearPDF

final class TransferTests: XCTestCase {
    func testReservedCommandsAndPathsAreNativeOnly() throws {
        let rejected = [
            #"{"op":"saved","id":1}"#,
            #"{"op":"recovered","id":2}"#,
            #"{"op":"open","id":3,"path":"/tmp/document.pdf"}"#
        ]
        for request in rejected {
            XCTAssertFalse(try XCTUnwrap(Command(request)).allowed)
        }
        let open = try XCTUnwrap(Command(#"{"op":"open","id":4}"#))
        XCTAssertTrue(open.allowed)
        XCTAssertEqual(open.id, 4)
        XCTAssertNil(Command(#"{"op":"open"}"#))
        XCTAssertFalse(Command.succeeded(Command.cancelled))
        XCTAssertFalse(Command.succeeded(Command.failure))
        XCTAssertTrue(Command.succeeded(#"{"ok":true}"#))
    }

    func testExportsUseFreshFilesAndUntrustedNamesCannotSetPaths() throws {
        for name in ["../../file.pdf", "/bad.pdf", ".hidden.pdf", "bad.txt"] {
            let first = try StagedPDF(name: name)
            let second = try StagedPDF(name: name)
            XCTAssertEqual(first.file.lastPathComponent, "Document copy.pdf")
            XCTAssertNotEqual(first.file, second.file)
            let exists = FileManager.default.fileExists(atPath: first.file.path)
            XCTAssertFalse(exists)
        }
    }

    func testImportMakesAPrivateCopyAndCleansUp() throws {
        let source = try StagedPDF(name: "sample.pdf")
        let bytes = Data("%PDF-1.7".utf8)
        try bytes.write(to: source.file)
        var copy: StagedPDF? = try StagedPDF(name: "open.pdf")
        let file = try XCTUnwrap(copy?.file)
        try copy?.importFile(source.file)
        XCTAssertEqual(try Data(contentsOf: file), bytes)
        copy = nil
        XCTAssertFalse(FileManager.default.fileExists(atPath: file.path))
        XCTAssertEqual(try Data(contentsOf: source.file), bytes)
    }

    func testEmptyAndInterruptedImportsAreNotAccepted() throws {
        let source = try StagedPDF(name: "Offline.pdf")
        try Data().write(to: source.file)
        let stage = try StagedPDF(name: "open.pdf")
        XCTAssertThrowsError(try stage.importFile(source.file))
        XCTAssertFalse(FileManager.default.fileExists(atPath: stage.file.path))
        for count in [0, 1, 1025] {
            XCTAssertThrowsError(try StagedPDF.verifyImport(
                expected: 1024, actual: count
            ))
        }
        try StagedPDF.verifyImport(expected: 1024, actual: 1024)
        try StagedPDF.verifyImport(expected: nil, actual: 1024)
        XCTAssertThrowsError(
            try StagedPDF.verifyImport(expected: nil, actual: 0)
        )
    }

    func testBackgroundTimeOnlyCoversEditsWithRecoveryWrites() {
        for op in ["rotate", "delete", "move", "fill", "mark", "undo", "redo"] {
            XCTAssertTrue(EditLease.needsTime(op))
        }
        for op in ["recover", "open", "render", "save", "state", "start"] {
            XCTAssertFalse(EditLease.needsTime(op))
        }
    }

    func testImportRefusesLargeFilesBeforeCopying() throws {
        let source = try StagedPDF(name: "Large.pdf")
        try Data().write(to: source.file)
        let writer = try FileHandle(forWritingTo: source.file)
        try writer.truncate(atOffset: UInt64(StagedPDF.limit + 1))
        try writer.close()
        let destination = try StagedPDF(name: "open.pdf")
        XCTAssertThrowsError(try destination.importFile(source.file)) { error in
            guard case FileIssue.oversized = error else {
                XCTFail("Expected the file size limit")
                return
            }
        }
        let path = destination.file.path
        XCTAssertFalse(FileManager.default.fileExists(atPath: path))
    }

    func testOfflineReaderIsBundled() throws {
        let bundle = Bundle(for: ReaderViewController.self)
        let root = try XCTUnwrap(bundle.resourceURL)
        let web = root.appendingPathComponent("web")
        let assets = [
            "index.html", "tokens.css", "fonts/Inter-Regular.ttf",
            "incoming.js", "detail.js", "about.js", "notices.generated.js"
        ]
        for name in assets + ["icon.png"] {
            let url = web.appendingPathComponent(name)
            let valid = FileManager.default.isReadableFile(atPath: url.path)
            XCTAssertTrue(valid, name)
        }
    }
}
