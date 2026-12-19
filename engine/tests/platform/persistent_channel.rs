//! The persistent messaging channel over the platform routes, with channels of the test's own: which
//! phones get one, `/ChannelValidation` and its reply, and what closes or re-creates it.

use crate::support::platform_world as fakes;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use fakes::*;
use phonelink_engine::config::EngineConfig;
use phonelink_engine::features::shared::nano_channels::ChannelOpenError;
use phonelink_engine::features::shared::persistent_channel::{
    ChannelOutcome, InternalChannels, MessagingChannel, OpenedInternal, PersistentChannels, VALIDATION_TARGET,
};
use phonelink_engine::nano::channel::message::InboundMessage;
use phonelink_engine::platform::ContextHandle;
use phonelink_engine::proto::platform_sdk::v1 as pb;
use phonelink_engine::types::{PartnerDisconnectReason, TraceContext};
use prost::Message;
use tokio::sync::{broadcast, mpsc, watch};

/// What the PC sent on a channel: `(target, body)`.
type Sent = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// One channel the fake opener handed out.
struct Opened {
    sent: Sent,
    reply: mpsc::UnboundedSender<InboundMessage>,
    close: watch::Sender<bool>,
    dropped: Arc<AtomicBool>,
}

impl Opened {
    fn sent(&self) -> Vec<(String, Vec<u8>)> {
        self.sent.lock().unwrap().clone()
    }

    fn reply(&self, body: Vec<u8>) {
        self.deliver(VALIDATION_TARGET, body);
    }

    fn deliver(&self, target: &str, body: Vec<u8>) {
        let message = InboundMessage { target: target.into(), body, flags: 0, message_id: 0 };
        let _ = self.reply.send(message);
    }

    fn is_dropped(&self) -> bool {
        self.dropped.load(Ordering::SeqCst)
    }
}

struct FakeChannel {
    sent: Sent,
    closed: watch::Receiver<bool>,
    dropped: Arc<AtomicBool>,
}

impl MessagingChannel for FakeChannel {
    fn send(&self, target: &str, body: &[u8]) -> Result<(), String> {
        self.sent.lock().unwrap().push((target.to_owned(), body.to_vec()));
        Ok(())
    }

    fn closed(&self) -> watch::Receiver<bool> {
        self.closed.clone()
    }
}

impl Drop for FakeChannel {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct FakeOpener {
    opened: Mutex<Vec<(String, Arc<Opened>)>>,
    traces: Mutex<Vec<TraceContext>>,
    /// A message the phone sends as soon as the channel opens, before the PC's validation.
    early: Mutex<Option<(String, Vec<u8>)>>,
}

impl FakeOpener {
    fn opened(&self) -> Vec<Arc<Opened>> {
        self.opened.lock().unwrap().iter().map(|(_, o)| o.clone()).collect()
    }

    fn trigger_ids(&self) -> Vec<String> {
        self.traces
            .lock()
            .unwrap()
            .iter()
            .map(|t| {
                assert!(t.trace_state.contains(&("ypScenarioId".into(), "persistentMessagingChannel".into())));
                t.trace_state.iter().find(|(k, _)| k == "ypTriggerId").unwrap().1.clone()
            })
            .collect()
    }
}

#[async_trait]
impl InternalChannels for FakeOpener {
    async fn open(&self, handle: &ContextHandle, trace: &TraceContext) -> Result<OpenedInternal, ChannelOpenError> {
        self.traces.lock().unwrap().push(trace.clone());
        let (reply, inbound) = mpsc::unbounded_channel();
        if let Some((target, body)) = self.early.lock().unwrap().take() {
            reply.send(InboundMessage { target, body, flags: 0, message_id: 0 }).unwrap();
        }
        let (close, closed) = watch::channel(false);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let opened = Arc::new(Opened { sent: sent.clone(), reply, close, dropped: dropped.clone() });
        self.opened.lock().unwrap().push((handle.context_source_id().to_owned(), opened));
        Ok(OpenedInternal { channel: Arc::new(FakeChannel { sent, closed, dropped }), inbound })
    }
}

struct Setup {
    w: World,
    opener: Arc<FakeOpener>,
    channels: Arc<PersistentChannels>,
    outcomes: broadcast::Receiver<(phonelink_engine::types::DcgClient, ChannelOutcome)>,
}

fn setup() -> Setup {
    let w = World::new(EngineConfig::default());
    let opener = Arc::new(FakeOpener::default());
    let channels = PersistentChannels::install(opener.clone(), w.routes.validator.clone(), w.sessions.clone());
    let outcomes = channels.outcomes();
    Setup { w, opener, channels, outcomes }
}

impl Setup {
    async fn outcome(&mut self) -> ChannelOutcome {
        let (partner, outcome) = self.outcomes.recv().await.unwrap();
        assert_eq!(partner, phone_id());
        outcome
    }

    /// The phone connects, and the channel its validation granted is opened and answered.
    async fn connect_and_keep(&mut self) -> Arc<Opened> {
        self.w.connect_phone().await;
        settle().await;
        let opened = self.opener.opened().last().cloned().expect("a channel opened");
        opened.reply(validation_reply());
        assert_eq!(self.outcome().await, ChannelOutcome::SuccessOffloadNotSupported);
        opened
    }
}

fn validation_reply() -> Vec<u8> {
    pb::ProtoPlatformChannelValidation {
        offload_availability: pb::ProtoOffloadAvailability::Disabled as i32,
        ..Default::default()
    }
    .encode_to_vec()
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_grants_the_channel_gets_one_validated_and_kept() {
    let mut s = setup();
    let opened = s.connect_and_keep().await;

    assert_eq!(s.opener.opened.lock().unwrap()[0].0, "phone-22222222", "on the phone's context handle");
    let sent = opened.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "/InternalMessaging/ChannelValidation");

    let message = pb::ProtoPlatformChannelValidation::decode(sent[0].1.as_slice()).unwrap();
    assert!(!message.is_offload_enabled);
    assert!(message.support_multiple_partners && message.support_device_proxy);
    assert_eq!(message.offload_availability, 0, "unset");
    assert_eq!(message.offload_version, 0, "unset");
    let trace = message.trace_context.unwrap();
    assert_eq!(trace.trace_state.get("ypTriggerId").map(String::as_str), Some("PartnerConnected"));
    assert_eq!(s.opener.trigger_ids(), ["PartnerConnected"]);

    assert!(s.channels.is_kept(&phone_id()));
    assert!(!opened.is_dropped());
    assert_eq!(s.w.phone_validation.count(), 1, "the connect's own validation, shared");
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_does_not_grant_the_channel_gets_none() {
    let mut s = setup();
    let body = pb::ProtoPlatformSessionValidationResponse {
        platform_capabilities: vec![1, 3],
        persistent_messaging_channel_version: 0,
        nano_transport_preference_version: 3,
    }
    .encode_to_vec();
    s.w.phone_validation
        .set_reply(Box::new(move |_| Some(platform(&[("ms-content-type", "application/x-binary")], &body))));

    s.w.connect_phone().await;
    assert_eq!(s.outcome().await, ChannelOutcome::PersistentMessagingChannelNotSupported);
    assert!(s.opener.opened().is_empty());
    assert_eq!(s.w.phone_validation.count(), 1, "the connect's own validation, shared");
}

#[tokio::test(start_paused = true)]
async fn no_reply_within_five_seconds_closes_the_channel() {
    let mut s = setup();
    s.w.connect_phone().await;
    settle().await;
    let opened = s.opener.opened()[0].clone();

    // The wait started when the channel opened, a few paused milliseconds ago.
    let start = tokio::time::Instant::now();
    assert_eq!(s.outcome().await, ChannelOutcome::ChannelValidationTimeOut);
    let waited = start.elapsed();
    assert!(waited > Duration::from_millis(4900) && waited <= Duration::from_secs(5), "{waited:?}");
    assert!(opened.is_dropped());
    assert!(!s.channels.is_kept(&phone_id()));
}

#[tokio::test(start_paused = true)]
async fn an_unparsable_reply_closes_the_channel() {
    let mut s = setup();
    s.w.connect_phone().await;
    settle().await;
    let opened = s.opener.opened()[0].clone();

    opened.reply(vec![0xFF]);
    assert_eq!(s.outcome().await, ChannelOutcome::ChannelValidationError);
    assert!(opened.is_dropped());
}

#[tokio::test(start_paused = true)]
async fn the_phones_disconnect_closes_the_channel_and_the_next_connect_opens_another() {
    let mut s = setup();
    let first = s.connect_and_keep().await;

    s.w.hub.partner_leaves(&phone_id(), PartnerDisconnectReason::NoticeFromHub);
    settle().await;
    assert!(first.is_dropped());
    assert!(!s.channels.is_kept(&phone_id()));

    let second = s.connect_and_keep().await;
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(s.opener.opened().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_channel_that_closes_while_the_phone_is_connected_is_created_again() {
    let mut s = setup();
    let first = s.connect_and_keep().await;

    first.close.send(true).unwrap();
    settle().await;
    assert!(first.is_dropped());
    let second = s.opener.opened().last().cloned().unwrap();
    assert!(!Arc::ptr_eq(&first, &second), "created again");

    second.reply(validation_reply());
    assert_eq!(s.outcome().await, ChannelOutcome::SuccessOffloadNotSupported);
    assert!(s.channels.is_kept(&phone_id()));
    assert_eq!(s.opener.trigger_ids(), ["PartnerConnected", "MessageChannelClosed"]);
}

#[tokio::test(start_paused = true)]
async fn a_reply_for_another_target_or_empty_fails_the_validation() {
    for (target, body) in [("/InternalMessaging/Other", validation_reply()), (VALIDATION_TARGET, Vec::new())] {
        let mut s = setup();
        s.w.connect_phone().await;
        settle().await;
        let opened = s.opener.opened()[0].clone();

        opened.deliver(target, body);
        assert_eq!(s.outcome().await, ChannelOutcome::ChannelValidationError, "{target}");
        assert!(opened.is_dropped());
    }
}

#[tokio::test(start_paused = true)]
async fn a_message_before_the_validation_is_not_its_reply() {
    let mut s = setup();
    *s.opener.early.lock().unwrap() = Some(("/InternalMessaging/Other".into(), b"x".to_vec()));
    let opened = s.connect_and_keep().await;
    assert!(!opened.is_dropped());
}

#[tokio::test(start_paused = true)]
async fn a_phone_connected_before_the_channels_are_installed_gets_one() {
    let w = World::new(EngineConfig::default());
    w.connect_phone().await;
    settle().await;

    let opener = Arc::new(FakeOpener::default());
    let channels = PersistentChannels::install(opener.clone(), w.routes.validator.clone(), w.sessions.clone());
    let mut outcomes = channels.outcomes();
    settle().await;

    opener.opened()[0].reply(validation_reply());
    assert_eq!(outcomes.recv().await.unwrap().1, ChannelOutcome::SuccessOffloadNotSupported);
    assert_eq!(w.phone_validation.count(), 1, "the connect's recorded validation");
}

#[tokio::test(start_paused = true)]
async fn the_engine_stopping_closes_the_channels_and_cancels_creations() {
    let mut s = setup();
    let kept = s.connect_and_keep().await;

    s.channels.stop().await;
    assert!(kept.is_dropped());
    assert!(!s.channels.is_kept(&phone_id()));

    // A creation waiting for its reply is cancelled: a timeout, without waiting.
    s.w.hub.partner_leaves(&phone_id(), PartnerDisconnectReason::NoticeFromHub);
    settle().await;
    s.w.connect_phone().await;
    settle().await;
    let waiting = s.opener.opened().last().cloned().unwrap();
    let start = tokio::time::Instant::now();
    s.channels.stop().await;
    assert_eq!(s.outcome().await, ChannelOutcome::ChannelValidationTimeOut);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(waiting.is_dropped());
}

#[tokio::test(start_paused = true)]
async fn a_channel_closed_before_it_is_kept_is_created_again() {
    let mut s = setup();
    s.w.connect_phone().await;
    settle().await;
    let first = s.opener.opened()[0].clone();

    first.reply(validation_reply());
    first.close.send(true).unwrap();
    assert_eq!(s.outcome().await, ChannelOutcome::SuccessOffloadNotSupported);
    settle().await;

    assert!(first.is_dropped());
    assert_eq!(s.opener.trigger_ids(), ["PartnerConnected", "MessageChannelClosed"]);
}
