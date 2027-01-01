// Host the bundled Bear PDF interface in one adaptive iPhone or iPad scene.
import UIKit
import WebKit

@main
final class BearApp: UIResponder, UIApplicationDelegate {
    typealias Options = [UIApplication.LaunchOptionsKey: Any]

    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: Options?
    ) -> Bool {
        StagedPDF.clearInterruptedTransfers()
        return true
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = ReaderViewController()
        self.window = window
        window.makeKeyAndVisible()
    }
}

final class ReaderViewController: UIViewController, WKNavigationDelegate {
    private let index = Bundle.main.url(
        forResource: "index", withExtension: "html", subdirectory: "web"
    )
    private var web: WKWebView?
    private var keyboardHeight: CGFloat?
    private var loadingReader = false
    private lazy var bridge = DocumentBridge(host: self)

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(bridge, name: "bear")
        let reader = WKWebView(frame: .zero, configuration: config)
        reader.navigationDelegate = self
        reader.allowsLinkPreview = false
        reader.scrollView.contentInsetAdjustmentBehavior = .never
        reader.translatesAutoresizingMaskIntoConstraints = false
        web = reader
        view.addSubview(reader)
        let safe = view.safeAreaLayoutGuide
        let keyboard = view.keyboardLayoutGuide
        NSLayoutConstraint.activate([
            reader.topAnchor.constraint(equalTo: safe.topAnchor),
            reader.bottomAnchor.constraint(equalTo: keyboard.topAnchor),
            reader.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            reader.trailingAnchor.constraint(equalTo: safe.trailingAnchor)
        ])
        NotificationCenter.default.addObserver(
            self, selector: #selector(textSizeChanged),
            name: UIContentSizeCategory.didChangeNotification, object: nil
        )
        loadReader()
    }

    private func loadReader() {
        // Deny remote subresources as well as navigations out of the app.
        let rules = """
        [{"trigger":{"url-filter":"^https?://"},"action":{"type":"block"}},
         {"trigger":{"url-filter":"^wss?://"},"action":{"type":"block"}}]
        """
        WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: "Offline", encodedContentRuleList: rules
        ) { [weak self] list, _ in
            guard let self, let web = self.web else { return }
            guard let list, self.index != nil else {
                self.showLoadError()
                return
            }
            web.configuration.userContentController.add(list)
            self.loadIndex()
        }
    }

    private func loadIndex() {
        guard let index, let web else { return }
        loadingReader = true
        let assets = index.deletingLastPathComponent()
        web.loadFileURL(index, allowingReadAccessTo: assets)
    }

    private func showLoadError() {
        let alert = UIAlertController(
            title: "Bear PDF could not start",
            message: "Check the installation and try again.",
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: "Try again", style: .default) {
            [weak self] _ in self?.loadReader()
        })
        present(alert, animated: true)
    }

    func accepts(_ message: WKScriptMessage) -> Bool {
        guard let index, let web else { return false }
        return message.webView === web && message.frameInfo.isMainFrame
            && web.url?.standardizedFileURL == index.standardizedFileURL
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        let file = action.request.url?.standardizedFileURL
        guard loadingReader, let index, action.targetFrame?.isMainFrame == true,
              file == index.standardizedFileURL else {
            decisionHandler(.cancel)
            return
        }
        loadingReader = false
        decisionHandler(.allow)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        syncTextSize()
        keyboardHeight = nil
        updateKeyboard()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        updateKeyboard()
    }

    private func updateKeyboard() {
        guard let web else { return }
        let end = view.safeAreaLayoutGuide.layoutFrame.maxY
        let height = max(0, end - web.frame.maxY)
        guard height != keyboardHeight else { return }
        keyboardHeight = height
        web.callAsyncJavaScript(
            "window.bearKeyboard?.(height)", arguments: ["height": height],
            in: nil, in: .page, completionHandler: nil
        )
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        // The render process may be reclaimed while switching apps.
        bridge.whenIdle { [weak self] in self?.loadIndex() }
    }

    @objc private func textSizeChanged(_ note: Notification) {
        syncTextSize()
    }

    private func syncTextSize() {
        let scale = UIFontMetrics(forTextStyle: .body).scaledValue(for: 16) / 16
        web?.callAsyncJavaScript(
            "window.bearTextScale(factor)", arguments: ["factor": scale],
            in: nil, in: .page, completionHandler: nil
        )
    }

    func respond(id: Int, json: String) {
        web?.callAsyncJavaScript(
            "window.bearReceive(id, JSON.parse(reply))",
            arguments: ["id": id, "reply": json],
            in: nil, in: .page, completionHandler: nil
        )
    }
}
