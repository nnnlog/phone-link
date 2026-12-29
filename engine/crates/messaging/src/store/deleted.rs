//! Conversations deleted from this computer only.
//!
//! The phone keeps its copy. A tombstone hides what the phone syncs again, and a message newer than
//! the deletion brings the conversation back.

use rusqlite::{Connection, OptionalExtension, params};

/// When `thread_id` was deleted from this computer, if it was.
pub fn deleted_at(c: &Connection, thread_id: i64) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT deleted_at_ms FROM deleted_conversation WHERE thread_id = ?1", [thread_id], |r| r.get(0))
        .optional()
}

/// Whether the conversation is hidden by a local delete for a message at `timestamp_ms`.
pub fn deleted_at_message(c: &Connection, thread_id: i64, timestamp_ms: i64) -> rusqlite::Result<bool> {
    Ok(deleted_at(c, thread_id)?.is_some_and(|deleted_at_ms| timestamp_ms <= deleted_at_ms))
}

/// Deletes the local messages of `thread_id` and remembers when, so the next sync does not bring
/// the old messages back. Conversation metadata stays so a new message can still arrive.
pub fn delete_conversation(c: &Connection, thread_id: i64, deleted_at_ms: i64) -> rusqlite::Result<()> {
    super::pending::delete_pending_sends_in_thread(c, thread_id)?;
    c.execute("DELETE FROM mms_part WHERE message_id IN (SELECT id FROM mms WHERE thread_id = ?1)", [thread_id])?;
    c.execute("DELETE FROM sms WHERE thread_id = ?1", [thread_id])?;
    c.execute("DELETE FROM mms WHERE thread_id = ?1", [thread_id])?;
    c.execute(
        "DELETE FROM rcs_file_transfer WHERE thread_id IN (SELECT id FROM rcs_conversation WHERE fallback_id = ?1)",
        [thread_id],
    )?;
    c.execute(
        "DELETE FROM rcs_chat WHERE thread_id IN (SELECT id FROM rcs_conversation WHERE fallback_id = ?1)",
        [thread_id],
    )?;
    c.execute(
        "INSERT INTO deleted_conversation (thread_id, deleted_at_ms) VALUES (?1, ?2)
         ON CONFLICT (thread_id) DO UPDATE SET deleted_at_ms = excluded.deleted_at_ms",
        params![thread_id, deleted_at_ms],
    )?;
    Ok(())
}

/// The timestamp boundary of a local deletion: messages at or before it stay hidden.
pub fn cutoff(c: &Connection, thread_id: i64) -> rusqlite::Result<i64> {
    Ok(deleted_at(c, thread_id)?.unwrap_or(i64::MIN))
}

/// The cutoff of an RCS conversation, whose messages hide with its fallback conversation.
pub(super) fn rcs_cutoff(c: &Connection, rcs_conversation_id: i64) -> rusqlite::Result<i64> {
    let fallback = super::unified_thread_of_rcs(c, rcs_conversation_id)?;
    match fallback {
        Some(thread_id) => cutoff(c, thread_id),
        None => Ok(i64::MIN),
    }
}
