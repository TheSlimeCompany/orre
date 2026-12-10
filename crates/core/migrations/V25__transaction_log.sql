-- A transaction's change log (SLI-174): one row per change to a user-facing
-- field of one transaction, with the field's value before and after, when it
-- was made and from where (`orre_core::change_log`). History starts here:
-- nothing earlier is copied in, `change_item` included.
--
-- `field` is a `change_item` field key, or `details` for a manual row's own
-- fields (account, date, time, amount, currency, merchant, description).
-- `old_value` and `new_value` are the canonical JSON `change_item` stores
-- (`change::Value::to_json`; money in integer minor units), and a details
-- value is `change_log::DetailsValue`. Rows are ordered by `id`; `at` is for
-- display and for finding a point in time.
--
-- `source` labels which program recorded the change ('app' or 'cli'). It is
-- a label, not a check: anyone who can write the file can write any row.
--
-- A row is never updated (the trigger below), but it can be deleted, and is
-- deleted with its transaction: `transaction_id` is this table's one
-- `ON DELETE CASCADE`, the same exception V23 makes (an entry means nothing
-- without its transaction). Core also deletes the rows itself before a
-- transaction goes (`removal`), as for every other table that points at
-- one. There is deliberately no BEFORE DELETE trigger: it would stop both.
-- `orre mcp` never reads this table, and export never writes it out.

CREATE TABLE transaction_log (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Cascades: the log belongs to its transaction and goes with it; deleting a transaction is already the user's explicit act, recorded by removal.
    transaction_id INTEGER NOT NULL REFERENCES "transaction" (id) ON DELETE CASCADE,
    field          TEXT    NOT NULL CHECK (field IN (
                       'category', 'merchant', 'user_note', 'tags', 'exclusion',
                       'split', 'share', 'reimbursable', 'links', 'details')),
    old_value      TEXT    NOT NULL CHECK (json_valid(old_value)),
    new_value      TEXT    NOT NULL CHECK (json_valid(new_value)),
    at             TEXT    NOT NULL
                           DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                           CHECK (at IS strftime('%Y-%m-%dT%H:%M:%fZ', at)),
    source         TEXT    NOT NULL CHECK (source IN ('app', 'cli')),
    -- The change batch that made it, when one did (an edit, a rule apply, a
    -- merge, an approval); NULL for the direct paths and undo's restores.
    -- No ON DELETE: nothing deletes a batch, and one named here can't go.
    batch_id       INTEGER REFERENCES change_batch (id),

    CHECK (old_value IS NOT new_value)
) STRICT;

-- The FK index, and the one read: a transaction's entries in order.
CREATE INDEX transaction_log_transaction ON transaction_log (transaction_id, id);
CREATE INDEX transaction_log_batch ON transaction_log (batch_id);

CREATE TRIGGER transaction_log_read_only
BEFORE UPDATE ON transaction_log
BEGIN
    SELECT RAISE(ABORT, 'a transaction log entry is read-only');
END;
