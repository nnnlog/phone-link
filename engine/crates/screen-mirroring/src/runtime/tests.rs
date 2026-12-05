use super::windows::disconnecting_change;
use crate::machine::{Details, SessionCommand as C};
use crate::wire::DisconnectingReason as R;

#[test]
fn disconnecting_changes_the_window_by_its_reason() {
    let closed = || Details::Closed { reason: None };
    let error = |code| Some((C::PhoneStateError, Details::Error { code }));
    let cases = [
        // (reason, the phone reports all its features disabled) → the window's change; `None` closes it
        (R::CloseAll, false, None),
        (R::CloseWindow, false, None),
        (R::AppIsMovedToAnotherDisplay, false, None),
        (R::Heat, false, Some((C::DeviceOverheat, closed()))),
        (R::Heat, true, Some((C::DeviceOverheat, closed()))),
        (R::MaxApps, false, Some((C::PeerConnectionClosedSuspended, closed()))),
        (R::PowerSavingMode, false, Some((C::PowerSavingMode, closed()))),
        (R::ScreenMirrorServiceStop, false, error(81)),
        (R::ScreenMirrorWorkflowStop, false, error(81)),
        (R::ScreenMirrorServiceStop, true, error(813)),
        (R::ScreenMirrorWorkflowStop, true, error(813)),
        (R::AppIsClosed, true, Some((C::PeerConnectionClosed, closed()))),
        (R::Unknown, false, Some((C::PeerConnectionClosed, closed()))),
    ];

    for (reason, all_features_disabled, expected) in cases {
        assert_eq!(
            disconnecting_change(reason, all_features_disabled),
            expected,
            "{reason:?} with all features disabled: {all_features_disabled}"
        );
    }
}
