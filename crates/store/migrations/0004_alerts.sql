-- 版4: 投票の締切の前に知らせるレース。人が選んだものなので、表の作り直しでは消さない。
-- その日のうちだけのものなので、書き出しには入れない
CREATE TABLE user_alerts (
    race_id     INTEGER PRIMARY KEY,
    created_at  TEXT NOT NULL,
    -- 知らせた時刻。まだなら NULL
    notified_at TEXT
) STRICT;
