-- データベース構造 版1。公開後は書き換えず、変更は次の番号のファイルに足す。
-- 時刻はすべて日本時間(+09:00)、race_date は 'YYYY-MM-DD'。
-- タイム・ST・試走は 1/1000 秒の整数 ("3.462" -> 3462)。読めない値は NULL にし、原本で確認する。
-- 走破タイムと試走の "0.000" は計測なしなので NULL。ST の "0.00" はありうるので残す。
-- race_id = YYYYMMDD * 1000 + place_code * 100 + race_no (例: 2026-12-26 伊勢崎 1R -> 20261226301)

------------------------------------------------------------
-- 1. 原本: API の応答を圧縮してそのまま残す。ここが唯一の正
------------------------------------------------------------
CREATE TABLE raw_responses (
    raw_id       INTEGER PRIMARY KEY,
    resource     TEXT NOT NULL,          -- 例: 'result/3/2026-12-26/1'
    fetched_at   TEXT NOT NULL,          -- この内容を最初に取得した時刻
    last_seen_at TEXT NOT NULL,          -- 同じ内容を最後に確認した時刻
    body_sha256  BLOB NOT NULL,
    body_z       BLOB NOT NULL           -- zlib 圧縮した JSON
) STRICT;
CREATE INDEX idx_raw_resource ON raw_responses(resource, raw_id);

-- 資源ごとの取得状況。「取り直さない」の判断はこの表だけで行う
CREATE TABLE resource_state (
    resource     TEXT PRIMARY KEY,
    state        TEXT NOT NULL CHECK (state IN ('provisional','final','empty','gone')),
    raw_id       INTEGER REFERENCES raw_responses(raw_id),
    checked_at   TEXT NOT NULL,
    parsed_by    INTEGER NOT NULL DEFAULT 0   -- 解析に使ったパーサーの版。読めなかったときは負
) STRICT, WITHOUT ROWID;

------------------------------------------------------------
-- 2. 派生: 原本からいつでも作り直せる
------------------------------------------------------------
CREATE TABLE venues (
    place_code INTEGER PRIMARY KEY,
    place_key  TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL
) STRICT;
INSERT INTO venues VALUES
    (2,'kawaguchi','川口'), (3,'isesaki','伊勢崎'), (4,'hamamatsu','浜松'),
    (5,'iizuka','飯塚'), (6,'sanyou','山陽');

CREATE TABLE meetings (
    meeting_id   INTEGER PRIMARY KEY,
    place_code   INTEGER NOT NULL REFERENCES venues(place_code),
    period_start TEXT NOT NULL,
    period_end   TEXT,
    title        TEXT,
    grade_code   INTEGER,
    grade_name   TEXT,
    nighter_name TEXT,
    UNIQUE (place_code, period_start)
) STRICT;

-- 開催日の一覧。まだ収集していない日も入る
CREATE TABLE race_days (
    place_code    INTEGER NOT NULL REFERENCES venues(place_code),
    race_date     TEXT NOT NULL,
    meeting_id    INTEGER NOT NULL REFERENCES meetings(meeting_id),
    day_no        INTEGER,
    final_race_no INTEGER,
    PRIMARY KEY (place_code, race_date)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_race_days_date ON race_days(race_date);

CREATE TABLE races (
    race_id         INTEGER PRIMARY KEY,
    place_code      INTEGER NOT NULL REFERENCES venues(place_code),
    race_date       TEXT NOT NULL,
    race_no         INTEGER NOT NULL,
    race_name       TEXT,
    class_code      INTEGER,
    distance_m      INTEGER,
    start_time      TEXT,
    vote_close_time TEXT,
    -- 発表時点
    pre_weather     TEXT, pre_temp REAL, pre_humid REAL, pre_road_temp REAL, pre_situation INTEGER,
    -- 発走時点
    race_weather    TEXT, race_temp REAL, race_humid REAL, race_road_temp REAL, race_situation INTEGER,
    UNIQUE (place_code, race_date, race_no)
) STRICT;
CREATE INDEX idx_races_date ON races(race_date);

CREATE TABLE players (
    player_code     TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    kana            TEXT,
    home_place_code INTEGER,
    graduation      TEXT,
    retired         INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

CREATE TABLE entries (
    race_id          INTEGER NOT NULL REFERENCES races(race_id) ON DELETE CASCADE,
    car_no           INTEGER NOT NULL,
    player_code      TEXT NOT NULL,
    age              INTEGER,
    rank             TEXT,
    handicap_m       INTEGER,
    bike_class       INTEGER,
    bike_name        TEXT,
    trial_ms         INTEGER,
    trial_retry_code INTEGER,
    absent           INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (race_id, car_no)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_entries_player ON entries(player_code, race_id);

-- 主キーは着順ではなく車番。同着や複数の事故者がいても行が消えない
CREATE TABLE results (
    race_id       INTEGER NOT NULL REFERENCES races(race_id) ON DELETE CASCADE,
    car_no        INTEGER NOT NULL,
    player_code   TEXT NOT NULL,
    finish_order  INTEGER,               -- 完走した選手だけ。事故・失格は NULL
    api_order     INTEGER,               -- API の値そのまま (事故は 9 を確認済み)
    accident_code INTEGER,
    accident_name TEXT,
    foul_code     TEXT,
    race_ms       INTEGER,
    st_ms         INTEGER,
    PRIMARY KEY (race_id, car_no)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_results_player ON results(player_code, race_id);

CREATE TABLE lap_positions (
    race_id INTEGER NOT NULL REFERENCES races(race_id) ON DELETE CASCADE,
    lap_no  INTEGER NOT NULL,            -- API の lapNo のまま
    car_no  INTEGER NOT NULL,
    rank    INTEGER NOT NULL,
    PRIMARY KEY (race_id, lap_no, car_no)
) STRICT, WITHOUT ROWID;

CREATE TABLE payouts (
    race_id      INTEGER NOT NULL REFERENCES races(race_id) ON DELETE CASCADE,
    bet_type     TEXT NOT NULL,          -- tns fns rtw rfw rt3 rf3 wid
    seq          INTEGER NOT NULL,
    combo        TEXT,
    finish_order INTEGER,
    refund_yen   INTEGER,
    popularity   INTEGER,
    votes        INTEGER,
    type_code    INTEGER,
    type_name    TEXT,
    PRIMARY KEY (race_id, bet_type, seq)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_payouts_refund ON payouts(bet_type, refund_yen);

-- オッズは取得のたびに 1 行。全組み合わせは原本に残し、表示するときに展開する
CREATE TABLE odds_snapshots (
    race_id    INTEGER NOT NULL REFERENCES races(race_id) ON DELETE CASCADE,
    fetched_at TEXT NOT NULL,
    raw_id     INTEGER NOT NULL REFERENCES raw_responses(raw_id),
    PRIMARY KEY (race_id, fetched_at)
) STRICT, WITHOUT ROWID;

-- レースをまたぐ集計で使う単勝・複勝だけを行にする。票のない 0.0 は NULL
CREATE TABLE win_odds (
    race_id    INTEGER NOT NULL,
    fetched_at TEXT NOT NULL,
    car_no     INTEGER NOT NULL,
    win        REAL,
    place_min  REAL,
    place_max  REAL,
    PRIMARY KEY (race_id, fetched_at, car_no),
    FOREIGN KEY (race_id, fetched_at) REFERENCES odds_snapshots(race_id, fetched_at) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- 出走表に付いてくる各選手の過去成績。未収集のレースの戦績を補う
CREATE TABLE past_runs (
    player_code   TEXT NOT NULL,
    race_id       INTEGER NOT NULL,      -- races に無いレースも入るので外部キーにしない
    finish_order  INTEGER,
    accident_name TEXT,
    class_code    INTEGER,
    situation     INTEGER,
    race_ms       INTEGER,
    trial_ms      INTEGER,
    st_ms         INTEGER,
    PRIMARY KEY (player_code, race_id)
) STRICT, WITHOUT ROWID;

-- 選手の戦績。収集済みの結果を優先し、無い分だけ past_runs で補う
CREATE VIEW player_runs AS
SELECT r.player_code, r.race_id, r.car_no, r.finish_order, r.accident_name,
       r.race_ms, e.trial_ms, r.st_ms, 'result' AS source
  FROM results r LEFT JOIN entries e ON e.race_id = r.race_id AND e.car_no = r.car_no
UNION ALL
SELECT p.player_code, p.race_id, NULL, p.finish_order, p.accident_name,
       p.race_ms, p.trial_ms, p.st_ms, 'program'
  FROM past_runs p
 WHERE NOT EXISTS (SELECT 1 FROM results r
                    WHERE r.player_code = p.player_code AND r.race_id = p.race_id);

------------------------------------------------------------
-- 3. 収集: 中断・再開と、アクセス量の管理
------------------------------------------------------------
CREATE TABLE collect_tasks (
    task_id    INTEGER PRIMARY KEY,
    resource   TEXT NOT NULL,
    priority   INTEGER NOT NULL,         -- 0: 画面操作, 1: 本日分, 2: 過去分
    state      TEXT NOT NULL DEFAULT 'queued' CHECK (state IN ('queued','done','failed')),
    attempts   INTEGER NOT NULL DEFAULT 0,
    last_error TEXT
) STRICT;
CREATE UNIQUE INDEX idx_tasks_queued ON collect_tasks(resource) WHERE state = 'queued';
CREATE INDEX idx_tasks_next ON collect_tasks(state, priority, task_id);

CREATE TABLE request_log (
    sent_at  TEXT NOT NULL,              -- 送信時刻
    resource TEXT NOT NULL,
    status   INTEGER                     -- HTTP ステータス。通信エラーは NULL
) STRICT;
CREATE INDEX idx_request_log_time ON request_log(sent_at);

------------------------------------------------------------
-- 4. ユーザーのデータ: 作り直せないので、書き出しと取り込みの対象
------------------------------------------------------------
CREATE TABLE user_favorites (
    player_code TEXT PRIMARY KEY,
    created_at  TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE user_race_memos (
    race_id    INTEGER PRIMARY KEY,
    memo       TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
