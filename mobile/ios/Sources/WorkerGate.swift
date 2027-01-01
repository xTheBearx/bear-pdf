// Own one dispatch slot until native work actually returns, even on timeout.
import Foundation

struct WorkerGate {
    final class Ticket {
        let deadline: DispatchTime
        let operation: String
        let coordinator: NSFileCoordinator?

        init(_ op: String, now: DispatchTime) {
            operation = op
            deadline = now + .seconds(15)
            coordinator = op == "open" ? NSFileCoordinator(filePresenter: nil)
                : nil
        }

        func checkTime(now: DispatchTime = .now()) throws {
            if now >= deadline { throw FileIssue.expired }
        }
    }

    enum Action: Equatable {
        case deliver, notifyTimeout, drop
    }

    private var active: Ticket?
    private(set) var draining = false
    private var suppressBootstrap = false
    private(set) var needsStart = false
    var busy: Bool { active != nil }

    // A reconnect itself can be in flight with needsStart set. Wait for
    // that reply too, unless the watchdog already disqualified it.
    var safeToReload: Bool { !busy || draining }

    // A fresh WebKit process asks to start automatically. It must show
    // the reconnect action before it can redisplay a potentially bad page.
    mutating func readerRestarted() {
        suppressBootstrap = true
        needsStart = true
    }

    mutating func checkIncoming(_ operation: String) -> String? {
        if suppressBootstrap && operation == "start" {
            suppressBootstrap = false
            return Command.interrupted
        }
        return rejection(operation)
    }

    func rejection(_ operation: String) -> String? {
        if draining { return Command.waitForWorker }
        if needsStart && operation != "start" { return Command.timeout }
        return busy ? Command.busy : nil
    }

    mutating func begin(
        _ operation: String, now: DispatchTime = .now()
    ) -> Ticket? {
        guard rejection(operation) == nil else { return nil }
        let ticket = Ticket(operation, now: now)
        active = ticket
        return ticket
    }

    mutating func expire(
        _ ticket: Ticket, now: DispatchTime = .now()
    ) -> Bool {
        guard active === ticket, !draining, now >= ticket.deadline else {
            return false
        }
        draining = true
        needsStart = true
        return true
    }

    mutating func complete(
        _ ticket: Ticket, reply: String, now: DispatchTime = .now()
    ) -> Action {
        guard active === ticket else { return .drop }
        defer {
            active = nil
            draining = false
        }
        if draining { return .drop }
        // The app may have been suspended while the watchdog was due.
        if expire(ticket, now: now) { return .notifyTimeout }
        if Command.requiresSync(reply) {
            needsStart = true
        } else if ticket.operation == "start" && Command.succeeded(reply) {
            needsStart = false
        }
        return .deliver
    }
}
