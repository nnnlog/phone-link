use super::*;
use crate::parse::{ConversationRow, MmsPartRow};

fn db() -> Connection {
    let mut c = Connection::open_in_memory().unwrap();
    let tx = c.transaction().unwrap();
    for migration in MIGRATIONS {
        tx.execute_batch(migration).unwrap();
    }
    tx.commit().unwrap();
    ensure_phone_state(&c).unwrap();
    c
}

fn conv(thread_id: i64, checksum: i64) -> ConversationRow {
    ConversationRow { thread_id, checksum, recipients: vec!["+1".into()], has_rcs: false }
}

#[test]
fn delete_conversation_removes_rows_and_hides_old_messages_only() {
    let c = db();
    upsert_conversation(&c, &conv(1, 10)).unwrap();
    delete_conversation(&c, 1, 1_000).unwrap();
    assert!(conversation(&c, 1).unwrap().is_some());
    assert_eq!(deleted_at(&c, 1).unwrap(), Some(1_000));
    assert!(deleted_at_message(&c, 1, 1_000).unwrap());
    assert!(!deleted_at_message(&c, 1, 1_001).unwrap());
}

#[test]
fn delta_deletes_absent_and_requests_new_or_changed() {
    let c = db();
    for (t, cs) in [(1, 10), (2, 20), (3, 30)] {
        upsert_conversation(&c, &conv(t, cs)).unwrap();
    }

    let requested = delta(&c, Table::Conversation, &[2, 3, 4], Some(&[20, 31, 40])).unwrap();
    assert_eq!(requested, vec![3, 4]);
    let left: Vec<i64> = ids_and_checksums(&c, Table::Conversation).unwrap().into_iter().map(|(i, _)| i).collect();
    assert_eq!(left, vec![2, 3]);

    // An empty list deletes everything; without checksums every checksum is 0.
    assert_eq!(delta(&c, Table::Conversation, &[], None).unwrap(), Vec::<i64>::new());
    assert!(ids_and_checksums(&c, Table::Conversation).unwrap().is_empty());

    upsert_conversation(&c, &conv(5, 0)).unwrap();
    upsert_conversation(&c, &conv(6, 7)).unwrap();
    assert_eq!(delta(&c, Table::Conversation, &[5, 6], None).unwrap(), vec![6]);
}

#[test]
fn anchors_complete_and_up_to_date() {
    let c = db();
    set_expected_anchor(&c, "sms", 5).unwrap();
    set_expected_anchor(&c, "mms", -1).unwrap();
    assert!(!is_up_to_date(&c).unwrap());

    complete_anchors(&c, &[("sms", 5)]).unwrap();
    let rows = anchors(&c).unwrap();
    assert_eq!(rows, vec![AnchorRow { content_type: "sms".into(), current: 5, expected: 5 }]);
    assert!(is_up_to_date(&c).unwrap());

    complete_anchors(&c, &[]).unwrap();
    assert!(anchors(&c).unwrap().is_empty(), "no anchors deletes every stored anchor");
    assert_eq!(current_anchor(&c, "sms").unwrap(), -1);
}

#[test]
fn pending_send_ids_are_never_reused() {
    let c = db();
    let a = insert_pending_send(&c, "a", 1, 0, SendOrigin::Conversation, "x", &[], -1, &[]).unwrap();
    assert_eq!(a, 1, "the counter starts at 1");
    assert_eq!(delete_pending_sends(&c, &[a, 99]).unwrap(), vec![a]);
    let b = insert_pending_send(&c, "b", 1, 0, SendOrigin::Conversation, "y", &[], -1, &[]).unwrap();
    assert_eq!(b, 2);
}

#[test]
fn rcs_participants_replace_missing_ones() {
    let c = db();
    upsert_participant(&c, 7, "010", "+8210").unwrap();
    upsert_participant(&c, 7, "x@rcs", "x@rcs").unwrap();

    set_rcs_participants(&c, 7, &["x@rcs".into(), "y@rcs".into()]).unwrap();

    assert_eq!(
        participants(&c, 7).unwrap(),
        vec![("x@rcs".to_string(), "x@rcs".to_string()), ("y@rcs".to_string(), "y@rcs".to_string())]
    );
}

#[test]
fn deleted_conversation_hides_restored_old_messages_but_shows_newer_ones() {
    let c = db();
    upsert_conversation(&c, &conv(1, 10)).unwrap();
    delete_conversation(&c, 1, 1_000).unwrap();

    let inbox = crate::consts::mailbox::INBOX;
    for (id, timestamp, body) in [(1, 500, "old"), (2, 2_000, "new")] {
        c.execute(
            "INSERT INTO sms (id, checksum, thread_id, timestamp_ms, from_address, to_address, body, subject, mailbox,
                              phone_read, pc_read, subscription_id, group_id)
             VALUES (?1, 0, 1, ?2, '+1', '+1', ?3, '', ?4, 0, 0, -1, -1)",
            params![id, timestamp, body, inbox],
        )
        .unwrap();
    }

    let counts = conversation_counts(&c, 1).unwrap();
    assert_eq!(counts.message_count, 1);
    assert_eq!(counts.pc_unread, 1);
    assert_eq!(counts.latest_ms, 2_000);
    assert_eq!(sms_in_thread(&c, 1).unwrap().iter().map(|s| s.row.id).collect::<Vec<_>>(), vec![2]);
    assert_eq!(latest_message(&c, 1).unwrap().unwrap().id, 2);
}

#[test]
fn delete_conversation_matches_rcs_reply_pending_sends_by_fallback_id() {
    let c = db();
    for (id, fallback) in [(70, 5), (5, 6)] {
        c.execute(
            "INSERT INTO rcs_conversation (id, checksum, fallback_id, conversation_type, recipients)
             VALUES (?1, 0, ?2, 0, '[\"+1\"]')",
            params![id, fallback],
        )
        .unwrap();
    }
    for (id, thread_id, origin) in [(1, 70, 3), (2, 5, 3), (3, 5, 0)] {
        c.execute(
            "INSERT INTO pending_send (id, temp_id, thread_id, created_ms, origin, status, failure_reason, body,
                                       recipients, subscription_id)
             VALUES (?1, ?2, ?3, 0, ?4, 0, NULL, 'x', '[]', -1)",
            params![id, format!("t{id}"), thread_id, origin],
        )
        .unwrap();
        c.execute(
            "INSERT INTO pending_send_part (send_id, idx, name, content_type, bytes) VALUES (?1, 0, '', 'text/plain', X'01')",
            [id],
        )
        .unwrap();
    }

    delete_conversation(&c, 5, 1_000).unwrap();

    assert_eq!(pending_sends(&c).unwrap().iter().map(|p| p.id).collect::<Vec<_>>(), vec![2]);
    let parts: i64 =
        c.query_row("SELECT COUNT(*) FROM pending_send_part WHERE send_id IN (1, 3)", [], |r| r.get(0)).unwrap();
    assert_eq!(parts, 0);
}

#[test]
fn mms_parts_keep_bytes_and_file_transfers_replace_them() {
    let c = db();
    let mut p = MmsPartRow {
        part_id: 1,
        message_id: 9,
        sequence: 0,
        content_id: String::new(),
        content_type: "image/png".into(),
        name: String::new(),
        text: String::new(),
        charset: 106,
        size: 3,
        bytes: Some(vec![1, 2, 3]),
    };

    upsert_mms_part(&c, &p).unwrap();
    p.bytes = None;
    upsert_mms_part(&c, &p).unwrap();

    assert_eq!(mms_part(&c, 1).unwrap().unwrap().bytes, Some(vec![1, 2, 3]));
}
