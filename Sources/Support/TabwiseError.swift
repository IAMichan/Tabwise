import Foundation

/// An error with a message that is already written for the user (translated through `tr`).
struct TabwiseError: LocalizedError, Equatable {
    let message: String

    init(_ message: String) { self.message = message }

    var errorDescription: String? { message }
}
