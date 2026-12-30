-- 版3: 旧アプリの表から組み立てた原本に印を付ける。
-- 1 のものは公式の応答そのままではなく、周回の順位などが欠けている
ALTER TABLE raw_responses ADD COLUMN imported INTEGER NOT NULL DEFAULT 0;
