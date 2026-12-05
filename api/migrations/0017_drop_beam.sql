-- 0017: Beam removed (static Thai QR, 0016). Close any Beam charge that never resolved so it cannot block member edits, and drop the sweep index.
UPDATE payments SET status = 'expired', updated_at = CAST(strftime('%s','now') AS INTEGER) * 1000 WHERE status = 'pending' AND beam_charge_id IS NOT NULL;
DROP INDEX IF EXISTS idx_payments_pending_beam;
