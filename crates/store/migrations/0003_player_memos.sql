-- 版3: 選手のメモ。レースのメモと同じく作り直せないので、書き出しと取り込みの対象
CREATE TABLE user_player_memos (
    player_code TEXT PRIMARY KEY,
    memo        TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT, WITHOUT ROWID;
