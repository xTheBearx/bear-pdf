// Keep user-granted file URLs in UIKit and run PDF work off the main thread.
import UIKit
import UniformTypeIdentifiers
import WebKit

@MainActor
final class DocumentBridge: NSObject, WKScriptMessageHandler,
    UIDocumentPickerDelegate, UIAdaptivePresentationControllerDelegate
{
    private weak var host: ReaderViewController?
    private let worker = DocumentWorker.shared
    private var transfer: Command?
    private var export: StagedPDF?
    private weak var picker: UIDocumentPickerViewController?
    private var onIdle: (() -> Void)?
    var incoming = IncomingPDF()

    init(host: ReaderViewController) {
        self.host = host
    }

    func userContentController(
        _ userContentController: WKUserContentController,
        didReceive message: WKScriptMessage
    ) {
        guard host?.accepts(message) == true,
              let command = Command(message.body) else {
            return
        }
        if let reason = worker.checkIncoming(command) {
            host?.respond(id: command.id, json: reason)
            return
        }
        guard command.allowed, transfer == nil, onIdle == nil else {
            host?.respond(id: command.id, json: Command.failure)
            return
        }
        if let token = command.incoming {
            accept(command, token)
            return
        }
        switch command.operation {
        case "open":
            transfer = command
            present(UIDocumentPickerViewController(
                forOpeningContentTypes: [.pdf], asCopy: false
            ))
        case "save":
            transfer = command
            execute(command) { ticket in
                try WorkerResult.prepare(command, ticket: ticket)
            }
        case "start":
            execute(command) { ticket in
                let path = try StagedPDF.recoveryDirectory().path
                return try WorkerResult(command.run(ticket, path: path))
            }
        default:
            execute(command) { ticket in
                try WorkerResult(command.run(ticket))
            }
        }
    }

    private func execute(
        _ command: Command, operation: @escaping DocumentWorker.Task
    ) {
        worker.submit(command, work: operation, reply: { result in
            if let stage = result.export, self.onIdle == nil {
                self.export = stage
                self.present(UIDocumentPickerViewController(
                    forExporting: [stage.file], asCopy: true
                ))
            } else {
                self.finish(command, result.json)
            }
        }, drained: { self.resumeReaderIfReady() })
    }

    private func present(_ chooser: UIDocumentPickerViewController) {
        guard let host, host.view.window != nil,
              host.presentedViewController == nil else {
            if let transfer { finish(transfer, Command.failure) }
            return
        }
        picker = chooser
        chooser.delegate = self
        chooser.allowsMultipleSelection = false
        chooser.modalPresentationStyle = .formSheet
        host.present(chooser, animated: true)
        chooser.presentationController?.delegate = self
    }

    func documentPicker(
        _ controller: UIDocumentPickerViewController,
        didPickDocumentsAt urls: [URL]
    ) {
        guard controller === picker, let command = transfer else { return }
        picker = nil
        guard let file = urls.first else {
            finish(command, Command.cancelled)
            return
        }
        if command.operation == "save" {
            // Only Files can confirm a copy. Keep edits until then.
            execute(command) { _ in WorkerResult(Command.saved()) }
        } else {
            open(command, file)
        }
    }

    private func accept(_ command: Command, _ token: String) {
        guard let file = incoming.consume(token) else {
            finish(command, Command.cancelled)
            return
        }
        if command.operation == "decline" {
            finish(command, #"{"ok":true}"#)
            return
        }
        transfer = command
        open(command, file)
    }

    private func open(_ command: Command, _ file: URL) {
        execute(command) { ticket in
            let stage = try StagedPDF(name: "Open.pdf")
            try stage.importFile(
                file, ticket: ticket, external: command.incoming != nil
            )
            return try withExtendedLifetime(stage) {
                try WorkerResult(command.run(
                    ticket, path: stage.file.path,
                    filename: file.lastPathComponent
                ))
            }
        }
    }

    func documentPickerWasCancelled(
        _ controller: UIDocumentPickerViewController
    ) {
        guard controller === picker, let command = transfer else { return }
        finish(command, Command.cancelled)
    }

    func presentationControllerDidDismiss(_ sheet: UIPresentationController) {
        if let picker, picker === sheet.presentedViewController {
            documentPickerWasCancelled(picker)
        }
    }

    // Never route a stale reply into a new page after WebKit was reclaimed.
    func whenIdle(_ action: @escaping () -> Void) {
        onIdle = action
        resumeReaderIfReady()
    }

    private func resumeReaderIfReady() {
        guard transfer == nil, let reload = onIdle else { return }
        guard worker.safeToReload else { return }
        onIdle = nil
        worker.readerRestarted()
        reload()
    }

    private func finish(_ command: Command, _ reply: String) {
        if command === transfer {
            picker = nil
            export = nil
            transfer = nil
        }
        if onIdle == nil {
            host?.respond(id: command.id, json: reply)
        } else {
            resumeReaderIfReady()
        }
    }
}
