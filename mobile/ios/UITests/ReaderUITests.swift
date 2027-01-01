// Exercise the shipped WKWebView on an iPhone or iPad without changing PDFs.
import XCTest

final class ReaderUITests: XCTestCase {
    @MainActor
    func testHelpSurvivesRotationAndBackgrounding() {
        continueAfterFailure = false
        let app = XCUIApplication()
        let device = XCUIDevice.shared
        let original = device.orientation
        defer { device.orientation = original }
        device.orientation = .portrait
        app.launch()
        let reader = app.webViews.firstMatch
        let help = reader.buttons["Help"]
        XCTAssertTrue(help.waitForExistence(timeout: 20))
        help.tap()
        let close = reader.buttons["Close"]
        XCTAssertTrue(close.waitForExistence(timeout: 5))
        device.orientation = .landscapeLeft
        XCTAssertTrue(close.isHittable)
        device.press(.home)
        app.activate()
        XCTAssertTrue(close.waitForExistence(timeout: 10))
        close.tap()
        XCTAssertTrue(help.waitForExistence(timeout: 5))
    }

    @MainActor
    func testLargeTypeCanReachHelpAndClose() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments += [
            "-UIPreferredContentSizeCategoryName",
            "UICTContentSizeCategoryAccessibilityExtraExtraExtraLarge"
        ]
        app.launch()
        let reader = app.webViews.firstMatch
        let help = reader.buttons["Help"]
        XCTAssertTrue(help.waitForExistence(timeout: 20))
        if !help.isHittable { reader.swipeUp() }
        help.tap()
        let close = reader.buttons["Close"]
        XCTAssertTrue(close.waitForExistence(timeout: 5))
        XCTAssertTrue(close.isHittable)
        close.tap()
        XCTAssertTrue(help.waitForExistence(timeout: 5))
    }
}
