//! Whether logind counts the session as idle (`IdleHint`), read when mirroring's idle check asks.

use super::METHOD_TIMEOUT;
use super::endpoint::{LOGIN1_SESSION_ENDPOINT, endpoint_proxy};
use crate::dbus::{Bus, LazyBus};

/// logind's `IdleHint` of this session, set by the desktop by its own idle policy.
pub struct SessionIdle {
    bus: LazyBus,
}

impl Default for SessionIdle {
    fn default() -> Self {
        Self { bus: LazyBus::new(Bus::System, Some(METHOD_TIMEOUT)) }
    }
}

impl SessionIdle {
    /// The session's `IdleHint` now.
    pub fn idle(&self) -> zbus::Result<bool> {
        let read = self
            .bus
            .connection()
            .and_then(|bus| endpoint_proxy(&bus, &LOGIN1_SESSION_ENDPOINT))
            .and_then(|session| session.get_property("IdleHint"));
        if let Err(e) = &read {
            self.bus.after_error(e);
        }
        read
    }
}
