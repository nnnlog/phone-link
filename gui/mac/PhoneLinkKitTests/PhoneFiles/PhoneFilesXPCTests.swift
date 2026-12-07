import Foundation
import Testing
@testable import PhoneLinkKit

/// The extension's end of a connection, in this process.
private final class ExtensionEnd: NSObject, NSXPCListenerDelegate, PhoneFilesExtension, @unchecked Sendable {
    private let identity: String

    init(identity: String) {
        self.identity = identity
    }

    func listener(_ listener: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
        connection.exportedInterface = NSXPCInterface(with: PhoneFilesExtension.self)
        connection.exportedObject = self
        connection.resume()
        return true
    }

    func attach(reply: @escaping @Sendable (String) -> Void) {
        reply(identity)
    }

    func progress(requestID: String, done: Int64, total: Int64) {}
}

@Suite struct PhoneFilesXPCTests {
    @Test func attachIsAnsweredWithTheProcessIdentityOverAConnection() async throws {
        let end = ExtensionEnd(identity: "process-1")
        let listener = NSXPCListener.anonymous()
        listener.delegate = end
        listener.resume()

        let connection = NSXPCConnection(listenerEndpoint: listener.endpoint)
        connection.remoteObjectInterface = NSXPCInterface(with: PhoneFilesExtension.self)
        connection.resume()
        defer {
            connection.invalidate()
            listener.invalidate()
        }

        let answer: Result<String, Error> = await withCheckedContinuation { continuation in
            let proxy = connection.remoteObjectProxyWithErrorHandler { @Sendable error in
                continuation.resume(returning: .failure(error))
            } as? PhoneFilesExtension
            guard let proxy else {
                continuation.resume(returning: .failure(CocoaError(.featureUnsupported)))
                return
            }

            proxy.attach { continuation.resume(returning: .success($0)) }
        }

        // The listener holds its delegate weakly.
        withExtendedLifetime(end) {}
        #expect(try answer.get() == "process-1")
    }
}
