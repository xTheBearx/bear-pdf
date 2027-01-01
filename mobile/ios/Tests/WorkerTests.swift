// Drive the watchdog with deterministic times and no native work or sleeps.
import XCTest
@testable import BearPDF

final class WorkerTests: XCTestCase {
    private let success = #"{"ok":true}"#

    func testTimeoutOnceAndWaitForWorkerBeforeReconnect() throws {
        var gate = WorkerGate()
        let began = DispatchTime.now()
        let edit = try XCTUnwrap(gate.begin("rotate", now: began))
        XCTAssertEqual(edit.deadline, began + .seconds(15))
        XCTAssertFalse(gate.expire(edit, now: began + .seconds(14)))
        XCTAssertNil(gate.begin("rotate"))
        XCTAssertEqual(gate.rejection("rotate"), Command.busy)
        XCTAssertTrue(gate.expire(edit, now: edit.deadline))
        XCTAssertFalse(gate.expire(edit, now: edit.deadline))
        XCTAssertNil(gate.begin("start"))
        XCTAssertEqual(gate.rejection("start"), Command.waitForWorker)
        XCTAssertTrue(Command.requiresSync(Command.waitForWorker))
        XCTAssertEqual(gate.complete(edit, reply: success), .drop)
        XCTAssertFalse(gate.busy)
        XCTAssertTrue(gate.needsStart)
        XCTAssertNil(gate.begin("save"))
        XCTAssertNil(gate.begin("close"))
        XCTAssertNil(gate.begin("discard"))
        let reconnect = try XCTUnwrap(gate.begin("start"))
        XCTAssertEqual(gate.complete(edit, reply: success), .drop)
        XCTAssertTrue(gate.busy)
        XCTAssertEqual(gate.complete(reconnect, reply: success), .deliver)
        XCTAssertFalse(gate.needsStart)
        XCTAssertNotNil(gate.begin("save"))
    }

    func testCompletionAfterDeadlinePrecedesTimerAndNeverExports() throws {
        var gate = WorkerGate()
        let job = try XCTUnwrap(gate.begin("save"))
        let after = job.deadline + .milliseconds(1)
        let action = gate.complete(job, reply: success, now: after)
        XCTAssertEqual(action, .notifyTimeout)
        XCTAssertFalse(gate.expire(job, now: after))
        let reconnect = try XCTUnwrap(gate.begin("start"))
        let failed = gate.complete(reconnect, reply: Command.failure)
        XCTAssertEqual(failed, .deliver)
        XCTAssertTrue(gate.needsStart)
        XCTAssertNil(gate.begin("open"))
        XCTAssertNil(gate.begin("save"))
    }

    func testLateTimerCannotInterruptTheNextCommand() throws {
        var gate = WorkerGate()
        let first = try XCTUnwrap(gate.begin("state"))
        XCTAssertEqual(gate.complete(first, reply: success), .deliver)
        let second = try XCTUnwrap(gate.begin("render"))
        XCTAssertFalse(gate.expire(first, now: first.deadline))
        let action = gate.complete(second, reply: Command.replyTooLarge)
        XCTAssertEqual(action, .deliver)
        XCTAssertTrue(gate.needsStart)
    }

    func testReloadRequiresAnExplicitStartAndNoStaleReplies() throws {
        var gate = WorkerGate()
        let first = try XCTUnwrap(gate.begin("open"))
        XCTAssertNotNil(first.coordinator)
        XCTAssertFalse(gate.safeToReload)
        XCTAssertTrue(gate.expire(first, now: first.deadline))
        XCTAssertTrue(gate.safeToReload)
        gate.readerRestarted()
        XCTAssertEqual(gate.checkIncoming("start"), Command.interrupted)
        XCTAssertEqual(gate.checkIncoming("start"), Command.waitForWorker)
        XCTAssertEqual(gate.complete(first, reply: success), .drop)
        XCTAssertEqual(gate.checkIncoming("render"), Command.timeout)
        XCTAssertNil(gate.checkIncoming("start"))
        let reconnect = try XCTUnwrap(gate.begin("start"))
        XCTAssertFalse(gate.safeToReload)
        XCTAssertNil(reconnect.coordinator)
        XCTAssertEqual(gate.complete(reconnect, reply: success), .deliver)
        XCTAssertTrue(gate.safeToReload)
        XCTAssertNil(gate.checkIncoming("displayed"))
    }

    func testIdleRestartCannotAutomaticallyOpenAnInterruptedFile() {
        var gate = WorkerGate()
        gate.readerRestarted()
        XCTAssertEqual(gate.checkIncoming("open"), Command.timeout)
        XCTAssertEqual(gate.checkIncoming("start"), Command.interrupted)
        XCTAssertTrue(Command.requiresSync(Command.interrupted))
        XCTAssertNil(gate.checkIncoming("start"))
    }

    func testLowHeadroomPreservesSaveAndClose() {
        for op in ["open", "render", "recover", "fill", "rotate"] {
            XCTAssertFalse(Command.hasRoom(for: op, available: 127 << 20))
            XCTAssertTrue(Command.hasRoom(for: op, available: 128 << 20))
        }
        for op in ["start", "save", "saved", "close", "state", "displayed"] {
            XCTAssertTrue(Command.hasRoom(for: op, available: 0))
        }
    }

    func testRequestLimitIsMeasuredInUTF8() {
        let text = String(repeating: "é", count: Command.requestLimit / 2)
        let request = #"{"id":4,"op":"search","text":"\#(text)"}"#
        XCTAssertLessThan(request.count, Command.requestLimit)
        XCTAssertNil(Command(request))
    }

    func testRefuseOversizeReplyBeforeStringConversion() {
        let text = String(repeating: "x", count: Command.replyLimit + 1)
        let reply = text.withCString {
            Command.boundedReply($0, available: Int.max)
        }
        XCTAssertEqual(reply, Command.replyTooLarge)
        let short = success.withCString {
            Command.boundedReply($0, available: 0)
        }
        XCTAssertEqual(short, success)
    }

    func testExpiredFileReadStopsBeforeWritingAnyBytes() throws {
        let source = try StagedPDF(name: "input.pdf")
        let copy = try StagedPDF(name: "copy.pdf")
        try Data("test".utf8).write(to: source.file)
        let past = DispatchTime(uptimeNanoseconds: 1)
        let job = WorkerGate.Ticket("open", now: past)
        XCTAssertThrowsError(try copy.importFile(source.file, ticket: job))
        XCTAssertFalse(FileManager.default.fileExists(atPath: copy.file.path))
    }

    func testOnlyBoundedNonemptyExportsCanBePresented() throws {
        let stage = try StagedPDF(name: "export.pdf")
        XCTAssertThrowsError(try stage.validateExport())
        try Data().write(to: stage.file)
        XCTAssertThrowsError(try stage.validateExport())
        let writer = try FileHandle(forWritingTo: stage.file)
        defer { try? writer.close() }
        try writer.truncate(atOffset: UInt64(StagedPDF.limit))
        XCTAssertNoThrow(try stage.validateExport())
        try writer.truncate(atOffset: UInt64(StagedPDF.limit + 1))
        XCTAssertThrowsError(try stage.validateExport())
    }
}
