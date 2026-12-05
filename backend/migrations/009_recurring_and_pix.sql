BEGIN;
SET LOCAL search_path TO finance, public;

ALTER TABLE bank_transactions ADD COLUMN pix_reference text;
ALTER TABLE bank_transactions ADD COLUMN is_debit boolean;
CREATE INDEX transactions_pix_reference ON bank_transactions(household_id, pix_reference)
WHERE pix_reference IS NOT NULL;

ALTER TABLE entries ADD COLUMN recurring_series uuid;
ALTER TABLE entries ADD COLUMN recurring_day integer;
WITH series AS (
    SELECT id, first_value(id) OVER occurrence AS series_id, extract(day FROM entry_date)::integer AS day
    FROM entries e
    WHERE recurring AND card_id IS NULL
        AND NOT EXISTS (SELECT 1 FROM bank_transactions t WHERE t.entry_id = e.id)
    WINDOW occurrence AS (PARTITION BY household_id, owner_id, lower(trim(description)), kind, shared
                          ORDER BY entry_date, id)
)
UPDATE entries e SET recurring_series = series.series_id, recurring_day = series.day
FROM series WHERE e.id = series.id;

CREATE TABLE recurring_months (
    household_id uuid NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    series_id uuid NOT NULL,
    month date NOT NULL,
    PRIMARY KEY (household_id, series_id, month)
);

INSERT INTO schema_migrations(version) VALUES (9);
COMMIT;
