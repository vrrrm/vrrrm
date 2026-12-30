-- 版2: 収集の依頼。collect_tasks.resource には Job の文字列が入る
-- (例: 'result/3/2026-12-26/1'、1日分は 'day/3/2026-12-26')
ALTER TABLE collect_tasks ADD COLUMN force INTEGER NOT NULL DEFAULT 0;  -- 1: 保存済みでも取り直す

-- 失敗した依頼は同じ優先度の最後に回す
DROP INDEX idx_tasks_next;
CREATE INDEX idx_tasks_next ON collect_tasks(state, priority, attempts, task_id);
