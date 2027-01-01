// Keep user-granted file URLs in UIKit and run PDF work off the main thread.
import UIKit
import UniformTypeIdentifiers
import WebKit

@MainActor
final class DocumentBridge: NSObject, WKScriptMessageHandler,
    UIDocumentPickerDelegate, UIAdaptivePresentationControllerDelegate
{
    private weak var host: ReaderViewController?
    private let worker = DispatchQueue(
        label: "BearPDF.document", qos: .userInitiated
    )
    private var transfer: Command?
    private var export: StagedPDF?
    private weak var picker: UIDocumentPickerViewController?
    private var onIdle: (() -> Void)?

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
        guard command.allowed, transfer == nil else {
            host?.respond(id: command.id, json: Command.failure)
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
            prepareExport(command)
        case "start":
            execute(command) {
                try command.run(path: StagedPDF.recoveryDirectory().path)
            }
        default:
            execute(command) { try command.run() }
        }
    }

    private func execute(
        _ command: Command, operation: @escaping () throws -> String
    ) {
        worker.async {
            let reply: String
            do {
                reply = try operation()
            } catch FileIssue.oversized {
                reply = Command.oversized
            } catch {
                reply = Command.failure
            }
            DispatchQueue.main.async { self.finish(command, reply) }
        }
    }

    private func prepareExport(_ command: Command) {
        worker.async {
            do {
                let stage = try StagedPDF(name: command.name)
                let reply = try command.run(path: stage.file.path)
                let ready = Command.succeeded(reply)
                DispatchQueue.main.async {
                    guard ready else {
                        self.finish(command, reply)
                        return
                    }
                    self.export = stage
                    self.present(UIDocumentPickerViewController(
                        forExporting: [stage.file], asCopy: true
                    ))
                }
            } catch {
                DispatchQueue.main.async {
                    self.finish(command, Command.failure)
                }
            }
        }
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
        chooser.presentationController?.delegate = self
        host.present(chooser, animated: true)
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
            execute(command) { Command.saved() }
        } else {
            execute(command) {
                let stage = try StagedPDF(name: "Open.pdf")
                try stage.importFile(file)
                return try withExtendedLifetime(stage) {
                    try command.run(
                        path: stage.file.path, filename: file.lastPathComponent
                    )
                }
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

    // Avoid sending replies from a dismissed WebKit process to a new page.
    func whenIdle(_ action: @escaping () -> Void) {
        onIdle = action
        if transfer == nil { drain() }
    }

    private func drain() {
        worker.async {
            DispatchQueue.main.async {
                self.onIdle?()
                self.onIdle = nil
            }
        }
    }

    private func finish(_ command: Command, _ reply: String) {
        if command === transfer {
            picker = nil
            export = nil
            transfer = nil
        }
        if onIdle == nil {
            host?.respond(id: command.id, json: reply)
        } else if transfer == nil {
            drain()
        }
    }
}
