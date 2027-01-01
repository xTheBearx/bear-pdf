// Exercise native Open In offers without launching Files or reading a URL.
import XCTest
@testable import BearPDF

final class IncomingTests: XCTestCase {
    func testReplacementDeclineAndReplay() throws {
        var pending = IncomingPDF()
        let first = URL(fileURLWithPath: "/provider/first.pdf")
        let next = URL(fileURLWithPath: "/provider/second.PDF")
        XCTAssertTrue(pending.offer(first))
        let stale = try XCTUnwrap(pending.token)
        XCTAssertTrue(pending.offer(next))
        let current = try XCTUnwrap(pending.token)
        XCTAssertNotEqual(stale, current)
        XCTAssertNil(pending.consume(stale))
        XCTAssertNil(pending.consume(nil))
        XCTAssertEqual(pending.consume(current), next)
        XCTAssertNil(pending.token)
        XCTAssertNil(pending.consume(current))
    }

    func testOnlyLocalPDFsCanBeOffered() throws {
        var pending = IncomingPDF()
        let good = URL(fileURLWithPath: "/provider/first.pdf")
        XCTAssertTrue(pending.offer(good))
        let original = try XCTUnwrap(pending.token)
        for value in [
            "https://example.org/file.pdf", "file://host/path/file.pdf",
            "file:///provider/file.txt", "file:///provider/name.pdf/"
        ] {
            let url = try XCTUnwrap(URL(string: value))
            XCTAssertFalse(pending.offer(url))
        }
        XCTAssertEqual(pending.consume(original), good)
    }

    func testWireCommandsDoNotAcceptPathsAsTokens() throws {
        let id = UUID().uuidString
        for op in ["open", "decline"] {
            let json = #"{"id":1,"op":"\#(op)","incoming":"\#(id)"}"#
            let command = try XCTUnwrap(Command(json))
            XCTAssertTrue(command.allowed)
            XCTAssertEqual(command.incoming, id)
        }
        for json in [
            #"{"id":1,"op":"open","incoming":false}"#,
            #"{"id":1,"op":"open","incoming":"/provider/file.pdf"}"#,
            #"{"id":1,"op":"decline"}"#,
            #"{"id":1,"op":"save","incoming":"\#(id)"}"#
        ] {
            XCTAssertFalse(try XCTUnwrap(Command(json)).allowed)
        }
    }

    func testInboxExceptionExcludesPrivateFiles() throws {
        let source = try StagedPDF(name: "Private.pdf")
        XCTAssertFalse(StagedPDF.fromInbox(source.file))
        let recovery = try StagedPDF.recoveryDirectory()
        XCTAssertFalse(StagedPDF.fromInbox(
            recovery.appendingPathComponent("recovery.pdf")
        ))
    }
}
