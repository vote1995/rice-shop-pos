-- 0016: static Thai QR (Krungthai ถุงเงิน) replaces Beam. One EMVCo payload per shop, rendered by the POS.
ALTER TABLE shops ADD COLUMN pay_qr_payload TEXT;
ALTER TABLE shops ADD COLUMN pay_qr_updated_at INTEGER;   -- unix ms
ALTER TABLE shops ADD COLUMN pay_qr_updated_by TEXT;      -- owner identity (email) that set it
