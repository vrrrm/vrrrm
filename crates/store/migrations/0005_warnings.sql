-- 版5: 競走戒告。反則失格に至らない、軽い妨害。保存済みの分は、表を作り直すときに原本から入る
ALTER TABLE results ADD COLUMN warned INTEGER NOT NULL DEFAULT 0;
