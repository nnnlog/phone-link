import Testing
@testable import PhoneLinkKit

@Suite struct PhoneFilesPeerTests {
    @Test func aRequestThatCrossedTheConnectionToItsProcessKeepsIt() {
        var peer = PhoneFilesPeer()

        // The request arrives after the connection was made and before its first call is answered.
        #expect(peer.asked(by: "a") == .keep)
        #expect(peer.hasRequests)
        #expect(peer.answered(by: "a") == .keep)
        #expect(!peer.hasRequests)

        // And once more after the answer.
        #expect(peer.asked(by: "a") == .keep)
    }

    @Test func aRequestOfAnotherProcessReplacesTheConnection() {
        var peer = PhoneFilesPeer()
        #expect(peer.answered(by: "a") == .keep)

        #expect(peer.asked(by: "b") == .replace)
    }

    @Test func aRequestKeptUntilTheAnswerReplacesAConnectionToAnotherProcess() {
        var peer = PhoneFilesPeer()
        #expect(peer.asked(by: "b") == .keep)

        #expect(peer.answered(by: "a") == .replace)
        #expect(!peer.hasRequests)
    }

    @Test func oneOtherProcessAmongTheKeptRequestsReplacesTheConnection() {
        var peer = PhoneFilesPeer()
        #expect(peer.asked(by: "a") == .keep)
        #expect(peer.asked(by: "b") == .keep)

        #expect(peer.answered(by: "a") == .replace)
    }
}
