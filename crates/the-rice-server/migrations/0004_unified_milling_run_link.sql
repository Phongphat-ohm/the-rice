-- The Rice v2.1+: Unified Milling Run link
-- Allows mill stock withdrawals (milling_batches) to optionally link to an open
-- custom_milling_runs session so a single floor run can process both mill stock
-- and customer custody bags while keeping legacy standalone batches (run_id IS NULL) intact.

ALTER TABLE milling_batches
    ADD COLUMN IF NOT EXISTS run_id UUID REFERENCES custom_milling_runs(id);

CREATE INDEX IF NOT EXISTS idx_milling_batches_run_id
    ON milling_batches(run_id);
