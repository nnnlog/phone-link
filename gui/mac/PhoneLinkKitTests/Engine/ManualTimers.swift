@testable import PhoneLinkKit

/// Timers whose time passes only when the test says so (`advance(by:)`): what a model does once a delay
/// has passed happens inside that call, and not before it.
@MainActor
final class ManualTimers: Timers {
    private var now: Duration = .zero
    private var scheduled: [Scheduled] = []
    private var started = 0

    func after(_ delay: Duration, _ action: @escaping @MainActor () -> Void) -> any PendingTimer {
        let timer = Scheduled(deadline: now + delay, order: started, action: action)
        started += 1
        scheduled.append(timer)
        return timer
    }

    /// The actions not yet run or cancelled.
    var waiting: Int {
        scheduled.count(where: { $0.action != nil })
    }

    /// Passes `duration`: runs each action whose delay has passed by its end, in the order of their
    /// deadlines, those the actions start included.
    func advance(by duration: Duration) {
        let end = now + duration
        while let next = scheduled
            .filter({ $0.action != nil && $0.deadline <= end })
            .min(by: { ($0.deadline, $0.order) < ($1.deadline, $1.order) }),
            let action = next.action
        {
            now = next.deadline
            next.action = nil
            action()
        }
        now = end
        scheduled.removeAll { $0.action == nil }
    }

    @MainActor
    private final class Scheduled: PendingTimer {
        let deadline: Duration
        let order: Int
        var action: (@MainActor () -> Void)?

        init(deadline: Duration, order: Int, action: @escaping @MainActor () -> Void) {
            self.deadline = deadline
            self.order = order
            self.action = action
        }

        func cancel() {
            action = nil
        }
    }
}
