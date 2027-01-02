-- 版6: 不成立のレース(中止を含む)。着順も払戻もなく、投票は返還される。事故の付いた走も、成績に数えない。
-- 保存済みの分は、表を作り直すときに原本から入る
ALTER TABLE races ADD COLUMN voided INTEGER NOT NULL DEFAULT 0;
ALTER TABLE past_runs ADD COLUMN voided INTEGER NOT NULL DEFAULT 0;

DROP VIEW player_runs;
CREATE VIEW player_runs AS
SELECT r.player_code, r.race_id, r.car_no, r.finish_order, r.accident_name,
       r.race_ms, e.trial_ms, r.st_ms, x.voided, 'result' AS source
  FROM results r JOIN races x USING (race_id)
  LEFT JOIN entries e ON e.race_id = r.race_id AND e.car_no = r.car_no
UNION ALL
SELECT p.player_code, p.race_id, NULL, p.finish_order, p.accident_name,
       p.race_ms, p.trial_ms, p.st_ms, p.voided, 'program'
  FROM past_runs p
 WHERE NOT EXISTS (SELECT 1 FROM results r
                    WHERE r.player_code = p.player_code AND r.race_id = p.race_id);
