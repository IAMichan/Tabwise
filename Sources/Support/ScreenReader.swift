import Foundation
import Vision

/// Which apps are never read, and on-device text recognition for the picture of a window. The image never leaves the
/// Mac; only recognized text goes into the model's prompt.
enum ScreenReader {
    /// Password managers and this app itself: never read, not by OCR, not through Accessibility.
    nonisolated static let excludedBundles: Set<String> = [
        "com.1password.1password", "com.agilebits.onepassword7", "com.agilebits.onepassword-osx", "com.apple.keychainaccess",
        "com.apple.Passwords", "com.bitwarden.desktop", "com.dashlane.dashlanephonefinal", "com.dashlane.Dashlane",
        "com.lastpass.LastPass", "com.lastpass.lastpassmacdesktop", "org.keepassxc.keepassxc", "com.keepassium.ios",
        "in.sinew.Enpass-Desktop", "in.sinew.Enpass7", "me.proton.pass.electron", "ch.protonmail.pass", "com.nordpass.macos.NordPass",
        "com.roboform.mac", "com.keeper.keeper", "com.apple.SecurityAgent", Bundle.main.bundleIdentifier ?? "nl.imdigital.tabwise"
    ]

    /// Each recognized line with its box (Vision's normalized rectangle, origin at the bottom left), in reading order.
    nonisolated static func recognizeLines(_ image: CGImage) async throws -> [(text: String, box: CGRect)] {
        try await withCheckedThrowingContinuation { continuation in
            // No QoS on purpose: Vision waits on its own worker threads, which have no QoS class.
            ocrQueue.async(flags: .noQoS) {
                autoreleasepool {
                    let request = VNRecognizeTextRequest()
                    request.recognitionLevel = .accurate
                    // Whatever language the window is in, and the user may switch per message.
                    request.automaticallyDetectsLanguage = true
                    request.usesLanguageCorrection = true
                    let handler = VNImageRequestHandler(cgImage: image, options: [:])
                    do {
                        try handler.perform([request])
                        let lines = (request.results ?? []).compactMap { observation -> (text: String, box: CGRect)? in
                            guard let text = observation.topCandidates(1).first?.string else { return nil }
                            return (text, observation.boundingBox)
                        }
                        continuation.resume(returning: lines)
                    } catch {
                        continuation.resume(throwing: error)
                    }
                }
            }
        }
    }

    private nonisolated static let ocrQueue = DispatchQueue(label: "autocomplete.screen.ocr", attributes: .concurrent)
}
