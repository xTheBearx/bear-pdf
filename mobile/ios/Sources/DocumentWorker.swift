// Serial native PDF dispatch. Only the main actor owns the watchdog state.
import Foundation

struct WorkerResult {
    let json: String
    let export: StagedPDF?

    init(_ json: String, export: StagedPDF? = nil) {
        self.json = json
        self.export = export
    }

    static func prepare(
        _ command: Command, ticket: WorkerGate.Ticket
    ) throws -> Self {
        let stage = try StagedPDF(name: command.name)
        let reply = try command.run(ticket, path: stage.file.path)
        guard Command.succeeded(reply) else { return Self(reply) }
        try ticket.checkTime()
        try stage.validateExport()
        return Self(reply, export: stage)
    }
}

@MainActor
final class DocumentWorker {
    static let shared = DocumentWorker()
    typealias Ticket = WorkerGate.Ticket
    typealias Task = (Ticket) throws -> WorkerResult
    typealias Reply = (WorkerResult) -> Void

    private let queue = DispatchQueue(
        label: "BearPDF.document", qos: .userInitiated,
        autoreleaseFrequency: .workItem
    )
    private var gate = WorkerGate()
    private var timer: DispatchSourceTimer?

    var safeToReload: Bool { gate.safeToReload }

    func readerRestarted() {
        gate.readerRestarted()
    }

    func checkIncoming(_ command: Command) -> String? {
        gate.checkIncoming(command.operation)
    }

    func submit(
        _ command: Command, work: @escaping Task, reply: @escaping Reply,
        drained: @escaping () -> Void
    ) {
        let op = command.operation
        guard let ticket = gate.begin(op) else {
            reply(WorkerResult(gate.rejection(op) ?? Command.busy))
            return
        }
        let lease = EditLease(operation: op)
        watch(ticket, reply: reply)
        queue.async {
            let result = Self.process(ticket, work)
            DispatchQueue.main.async {
                lease.end()
                self.finish(ticket, result, reply)
                drained()
            }
        }
    }

    private func watch(_ ticket: Ticket, reply: @escaping Reply) {
        let alarm = DispatchSource.makeTimerSource(queue: .main)
        alarm.schedule(deadline: ticket.deadline, leeway: .nanoseconds(0))
        alarm.setEventHandler { [weak self] in
            guard let self, self.gate.expire(ticket) else { return }
            // Cancels a pending provider wait. If its read has already
            // begun, the worker keeps its slot until the read returns.
            ticket.coordinator?.cancel()
            reply(WorkerResult(Command.timeout))
        }
        timer = alarm
        alarm.resume()
    }

    private func finish(
        _ ticket: Ticket, _ result: WorkerResult, _ reply: Reply
    ) {
        timer?.cancel()
        timer = nil
        switch gate.complete(ticket, reply: result.json) {
        case .deliver: reply(result)
        case .notifyTimeout: reply(WorkerResult(Command.timeout))
        case .drop: break
        }
    }

    private nonisolated static func process(
        _ ticket: Ticket, _ work: Task
    ) -> WorkerResult {
        let free = Command.availableMemory
        guard Command.hasRoom(for: ticket.operation, available: free) else {
            return WorkerResult(Command.memory)
        }
        do {
            try ticket.checkTime()
            return try work(ticket)
        } catch FileIssue.oversized {
            return WorkerResult(Command.oversized)
        } catch FileIssue.incomplete {
            return WorkerResult(Command.incomplete)
        } catch FileIssue.expired {
            return WorkerResult(Command.timeout)
        } catch {
            if ticket.operation == "open" {
                return WorkerResult(Command.providerError)
            }
            return WorkerResult(Command.failure)
        }
    }
}
