-- Budget alerts are sent per finance scope (a member's DM), so dedupe them per scope.
-- Earlier alerts went to the whole household; they keep the scope 'household'.
CREATE TABLE spend_budget_alerts_scoped (
    scope TEXT NOT NULL,
    month TEXT NOT NULL,
    category TEXT NOT NULL,
    threshold INTEGER NOT NULL,
    sent_at TEXT NOT NULL,
    PRIMARY KEY (scope, month, category, threshold)
);
INSERT INTO spend_budget_alerts_scoped (scope, month, category, threshold, sent_at)
    SELECT 'household', month, category, threshold, sent_at FROM spend_budget_alerts;
DROP TABLE spend_budget_alerts;
ALTER TABLE spend_budget_alerts_scoped RENAME TO spend_budget_alerts;
