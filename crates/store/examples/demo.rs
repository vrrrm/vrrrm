//! 架空の開催を、新しい DB に入れる。画面の写真と、画面を開くテスト(`npm run test:screens`)に使う。
//!
//! 選手もレースもすべて作りもの。過去のレースを1走ずつ作り、近況もそこから数えるので、
//! 結果、過去成績、近況は互いに合う。乱数の種は決めてあるので、日付のほかは毎回同じになる。
//!
//! ```text
//! cargo run -p store --example demo -- 作る DB の場所 [今日の日付]
//! ```

use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use parse::fixtures::{make_partial, make_void, mark_all_absent};
use serde_json::{Map, Value, json};
use std::error::Error;
use std::path::PathBuf;
use store::{RaceKey, Resource, Store, jst_now};

type Done = Result<(), Box<dyn Error>>;
/// 買い目の車(0 始まり)と、当たる見込み
type Bet = (Vec<usize>, f64);

const FAMILY: [(&str, &str); 12] = [
    ("見本", "ミホン"),
    ("模擬", "モギ"),
    ("標本", "ヒョウホン"),
    ("例示", "レイジ"),
    ("練習", "レンシュウ"),
    ("架空", "カクウ"),
    ("想定", "ソウテイ"),
    ("習作", "シュウサク"),
    ("試作", "シサク"),
    ("雛形", "ヒナガタ"),
    ("仮名", "カメイ"),
    ("作例", "サクレイ"),
];
const GIVEN: [(&str, &str); 8] = [
    ("一郎", "イチロウ"),
    ("二郎", "ジロウ"),
    ("三郎", "サブロウ"),
    ("四郎", "シロウ"),
    ("五郎", "ゴロウ"),
    ("六郎", "ロクロウ"),
    ("七郎", "シチロウ"),
    ("八郎", "ハチロウ"),
];
const BIKES: [&str; 8] =
    ["カクウ7", "ヒナガタ2", "サンプル1", "テスト号", "レイ", "デモ3", "ミホン", "トライアル"];
/// 場のコードと、公式の英字の名前
const PLACES: [(i64, &str, &str); 5] = [
    (2, "kawaguchi", "川口"),
    (3, "isesaki", "伊勢崎"),
    (4, "hamamatsu", "浜松"),
    (5, "iizuka", "飯塚"),
    (6, "sanyou", "山陽"),
];
const KAWAGUCHI: i64 = 2;
const ISESAKI: i64 = 3;
/// 10 日ごとに3日間ずつあった開催の場。最後が、昨日終わった伊勢崎
const MEETINGS: [i64; 16] = [4, 6, 5, 2, 3, 4, 5, 6, 3, 2, 4, 5, 6, 3, 2, 3];
/// 最終日を集めてある開催
const COLLECTED: [usize; 4] = [4, 8, 13, 15];
/// 一昨日のうち、オッズを取り逃したレース
const MISSED_ODDS: [usize; 3] = [4, 5, 9];
/// 一昨日のうち、1周で不成立になったレース
const VOIDED: usize = 6;
/// ナイターだった開催。最終日の 12R だけ、距離が長い
const NIGHT: usize = 13;
/// その最終日のうち、走り終えてすぐに取ったので、途中の結果のままのレース
const PARTIAL: usize = 11;
const RACES: usize = 12;
/// 反則、戒告、再試走のあった、昨日のレース
const NOTED: usize = 8;
/// 再試走になった車番
const RETRIAL: usize = 2;
const HANDICAP: [i64; 8] = [0, 0, 10, 10, 20, 20, 20, 30];
/// 昨日の 12R のオッズを取った時点(締切の何分前か)
const ODDS_TAKEN: [i64; 10] = [150, 120, 95, 70, 50, 35, 22, 12, 6, 2];

fn main() -> Done {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().ok_or("作る DB の場所を指定してください")?);
    let today = args.next().map_or_else(|| Ok(jst_now().date()), |day| day.parse())?;
    // ふだんのデータに混ぜないように、新しいファイルにしか書かない
    if path.exists() {
        return Err(format!("{} はもうあります。消すか、別の場所を指定してください", path.display()).into());
    }
    Demo::new(Store::open(&path)?, today).run()?;
    println!("{} に架空の開催を入れました(今日は {today})", path.display());
    Ok(())
}

/// 決まった種から作る乱数(splitmix64)
struct Dice(u64);

impl Dice {
    /// 0 以上 1 未満
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// 平均 0、標準偏差 `spread` のばらつき
    fn wobble(&mut self, spread: f64) -> f64 {
        ((0..12).map(|_| self.unit()).sum::<f64>() - 6.0) * spread
    }

    fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }

    fn shuffled(&mut self, n: usize) -> Vec<usize> {
        let mut list: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            list.swap(i, self.below(i + 1));
        }
        list
    }
}

struct Rider {
    code: String,
    name: String,
    kana: String,
    home: i64,
    graduation: usize,
    /// 良走路の 100m あたりの秒数
    pace: f64,
    /// 湿走路で遅くなる分
    wet: f64,
    start: f64,
    /// 古い順
    runs: Vec<Run>,
}

/// 走り終えた1走
struct Run {
    date: Date,
    place: i64,
    race_no: usize,
    situation: i64,
    /// 事故と欠車は 9
    order: usize,
    accident: Option<&'static str>,
    time: Option<f64>,
    trial: Option<f64>,
    st: Option<f64>,
    is_final: bool,
    /// レースが不成立になったか
    voided: bool,
}

struct Day {
    place: i64,
    start: Date,
    day_no: i64,
    situation: i64,
    night: bool,
}

impl Day {
    fn date(&self) -> Date {
        self.start.saturating_add((self.day_no - 1).days())
    }

    /// 3100m は6周、4100m は8周
    fn distance(&self, race_no: usize) -> i64 {
        if self.night && self.day_no == 3 && race_no == RACES { 4100 } else { 3100 }
    }

    fn meeting(&self) -> Value {
        let (grade, name) = if self.place == ISESAKI { (0, "普通開催") } else { (3, "G2") };
        let mut v = json!({
            "gradeCode": grade, "gradeName": name, "title": "見本杯オートレース", "titleCsv": "見本杯",
            "periodStartDate": self.start.to_string(),
            "periodEndDate": self.start.saturating_add(2.days()).to_string(), "paragraphday": self.day_no,
            "nighterCode": self.night.then_some(3), "nighterName": self.night.then_some("ミッドナイト")
        });
        merge(&mut v, place(self.place));
        v
    }
}

/// 1レースの出走。並びは車番の順
struct Race {
    no: usize,
    distance: i64,
    riders: Vec<usize>,
    trial: Vec<Option<f64>>,
    /// 勝つ見込み。オッズの元にする
    chance: Vec<f64>,
}

/// 走った結果。並びは車番の順
struct Outcome {
    runs: Vec<Run>,
    /// 周ごとの、先頭からの車(0 始まり)。最後はゴールの順
    laps: Vec<Vec<usize>>,
}

struct Demo {
    store: Store,
    today: Date,
    dice: Dice,
    riders: Vec<Rider>,
}

impl Demo {
    fn new(store: Store, today: Date) -> Self {
        let mut dice = Dice(20_261_231);
        let riders = (0..FAMILY.len() * GIVEN.len())
            .map(|i| {
                // 続けて並ぶ人の姓も名も変わり、96 人とも別の名前になる
                let (family, given) = (FAMILY[i % FAMILY.len()], GIVEN[(i / FAMILY.len() + i) % GIVEN.len()]);
                Rider {
                    code: format!("{:04}", i + 1),
                    name: format!("{}　{}", family.0, given.0),
                    kana: format!("{}　{}", family.1, given.1),
                    home: PLACES[dice.below(PLACES.len())].0,
                    graduation: 23 + dice.below(15),
                    pace: 3.41 + dice.wobble(0.012),
                    wet: 0.27 + dice.wobble(0.02),
                    start: 0.16 + dice.wobble(0.012),
                    runs: Vec::new(),
                }
            })
            .collect();
        Self { store, today, dice, riders }
    }

    fn run(mut self) -> Done {
        let morning = self.today.at(8, 30, 0, 0);
        for (m, &place) in MEETINGS.iter().enumerate() {
            let last = self.last_day(m);
            for day_no in 1..=3 {
                let situation = match self.dice.below(20) {
                    0..=12 => 0,
                    13..=16 => 1,
                    17..=18 => 5,
                    _ => 2,
                };
                let day =
                    Day { place, start: last.saturating_sub(2.days()), day_no, situation, night: m == NIGHT };
                let newest = m == MEETINGS.len() - 1;
                let collect = COLLECTED.contains(&m) && (day_no == 3 || newest && day_no == 2);
                let day = if collect && newest { Day { situation: 0, ..day } } else { day };
                self.hold(&day, collect, newest)?;
            }
        }
        self.today(morning)?;
        self.store.backup_made(morning.saturating_sub(3.days()))?;

        let players: Vec<Value> = self
            .riders
            .iter()
            .map(|r| {
                let mut v = json!({"playerCode": r.code, "playerName": r.name, "playerNameKana": r.kana});
                merge(&mut v, place(r.home));
                v
            })
            .collect();
        self.store.ingest(&Resource::Players, &json!([{"key": "A", "playerList": players}]), morning)?;
        self.keep_own_notes(morning)
    }

    /// 開催の最終日。10 日ごとにあり、最後の開催は昨日終わった
    fn last_day(&self, meeting: usize) -> Date {
        let ago = 1 + 10 * (MEETINGS.len() - 1 - meeting) as i64;
        self.today.saturating_sub(ago.days())
    }

    /// 1日分を走らせる。`collect` のときは、集めたことにして DB に入れる
    fn hold(&mut self, day: &Day, collect: bool, newest: bool) -> Done {
        let date = day.date();
        let fetched = date.saturating_add(1.day()).at(8, 0, 0, 0);
        let races = self.draw(day);
        for race in &races {
            // 前の日までの成績が付くので、結果を足す前に作る
            let program = collect.then(|| self.program(race, date, &races));
            // 昨日の 5R は2台が事故、6R は先頭でゴールした車が失格、7R は1台が欠車、8R は反則と戒告と再試走
            let last_day = newest && day.day_no == 3;
            let special = if last_day { race.no } else { 0 };
            let mut outcome = self.go(day, race, special);
            // 写真に撮るレースなので、後ろから追い上げて勝つまで走り直す
            while last_day && race.no == RACES && !outcome.laps[0][4..].contains(&outcome.laps[6][0]) {
                outcome = self.go(day, race, special);
            }
            let voided = newest && day.day_no == 2 && race.no == VOIDED;
            if voided {
                // 1台の転倒に巻き込まれて止まった。事故が付くのは、その1台だけ
                for run in &mut outcome.runs {
                    (run.order, run.time, run.accident, run.voided) = (9, None, None, true);
                }
                outcome.runs[4].accident = Some("他落");
            }
            if let Some(mut program) = program {
                let key = RaceKey::new(day.place, date, i64::try_from(race.no)?)?;
                // 不成立のレースには、発走時の天候がないことがある
                self.store.ingest(&Resource::Info(key), &info(day, race.no, !voided), fetched)?;
                let missed = newest && day.day_no == 2 && MISSED_ODDS.contains(&race.no);
                let absent = outcome.runs.iter().position(|r| r.accident == Some("欠責"));
                let mut chance = race.chance.clone();
                if let Some(i) = absent {
                    chance[i] = 0.0;
                    program["playerList"][i]["absent"] = json!("K");
                    program["playerList"][i]["trialRunTime"] = json!("");
                }
                if voided {
                    // オッズもすべて空になる
                    mark_all_absent(&mut program);
                    chance.fill(0.0);
                }
                if special == NOTED {
                    program["playerList"][RETRIAL - 1]["trialRetryCode"] = json!(1);
                }
                self.store.ingest(&Resource::Program(key), &program, fetched)?;
                if last_day && race.no == RACES {
                    self.watch_odds(key, &chance)?;
                }
                let mut result = self.result(race, &outcome, &chance);
                if voided {
                    make_void(&mut result);
                }
                if special == NOTED {
                    note(&mut result);
                }
                let mut seen = fetched;
                if day.night && race.no == PARTIAL {
                    make_partial(&mut result);
                    seen = date.at(21, 0, 0, 0);
                }
                self.store.ingest(&Resource::Result(key), &result, seen)?;
                if !missed {
                    self.store.ingest(&Resource::Odds(key), &odds(&chance, fetched), fetched)?;
                }
            }
            for (&rider, run) in race.riders.iter().zip(outcome.runs) {
                self.riders[rider].runs.push(run);
            }
        }
        Ok(())
    }

    /// 締切まで、何度もオッズを取った
    fn watch_odds(&mut self, key: RaceKey, chance: &[f64]) -> Done {
        let (_, close) = times(key.race_no.into());
        for minutes in ODDS_TAKEN {
            let noise = 0.02 + 0.0012 * minutes as f64;
            let seen: Vec<f64> = chance.iter().map(|c| c * self.dice.wobble(noise).exp()).collect();
            let total: f64 = seen.iter().sum();
            let seen: Vec<f64> = seen.iter().map(|c| c / total).collect();
            let at = key.date.at(0, 0, 0, 0).saturating_add((close - minutes).minutes());
            self.store.ingest(&Resource::Odds(key), &odds(&seen, at), at)?;
        }
        Ok(())
    }

    /// 全員を8人ずつに分ける。速い人ほど大きい車番で、ハンデが重い
    fn draw(&mut self, day: &Day) -> Vec<Race> {
        let order = self.dice.shuffled(self.riders.len());
        (1..)
            .zip(order.chunks(8))
            .map(|(no, chunk)| {
                let mut riders = chunk.to_vec();
                riders.sort_by(|a, b| self.riders[*b].pace.total_cmp(&self.riders[*a].pace));
                let pace: Vec<f64> = riders.iter().map(|&r| self.pace(r, day.situation)).collect();
                let trial = pace.iter().map(|p| Some(p - 0.06 + self.dice.wobble(0.008))).collect();
                let distance = day.distance(no);
                let expected: Vec<f64> =
                    pace.iter().zip(HANDICAP).map(|(p, h)| p * (distance + h) as f64 / 100.0).collect();
                let weight: Vec<f64> = expected.iter().map(|t| ((expected[0] - t) / 0.35).exp()).collect();
                let total: f64 = weight.iter().sum();
                Race { no, distance, riders, trial, chance: weight.iter().map(|w| w / total).collect() }
            })
            .collect()
    }

    /// 速い順に 32 人ずつ、S、A、B
    fn rank(&self, rider: usize) -> String {
        let ahead = self.riders.iter().filter(|r| r.pace < self.riders[rider].pace).count();
        format!("{}-{}", ["S", "A", "B"][ahead / 32], ahead % 32 + 1)
    }

    fn pace(&self, rider: usize, situation: i64) -> f64 {
        let r = &self.riders[rider];
        r.pace + r.wet * [0.0, 1.0, 0.1, 0.0, 0.0, 0.4][situation as usize]
    }

    fn go(&mut self, day: &Day, race: &Race, special: usize) -> Outcome {
        // 車ごとに、周の終わりとゴールに着く時刻を出す。`None` は、そこまで走れなかった
        let goal = (race.distance / 500) as usize;
        let mut st = Vec::new();
        let mut marks: Vec<Vec<Option<f64>>> = Vec::new();
        let mut accidents: Vec<Option<&'static str>> = vec![None; 8];
        for (car, &rider) in race.riders.iter().enumerate() {
            let start = self.riders[rider].start + self.dice.wobble(0.02);
            let pace = self.pace(rider, day.situation) + self.dice.wobble(0.01);
            let mut at = start;
            let mut mark = Vec::new();
            for lap in 0..=goal {
                let meters = [500.0, 100.0][usize::from(lap == goal)]
                    + if lap == 0 { HANDICAP[car] as f64 } else { 0.0 };
                at += (pace + self.dice.wobble(0.02)) * meters / 100.0;
                mark.push(Some(at));
            }
            accidents[car] = match (special, car + 1) {
                (5, 6) => Some("落車"),
                (5, 2) => Some("他落"),
                (7, 3) => Some("欠責"),
                _ if special == 0 && self.dice.below(90) == 0 => Some("反妨"),
                _ => None,
            };
            let ran = match accidents[car] {
                Some("落車" | "他落") => 3,
                Some("欠責") => 0,
                _ => goal + 1,
            };
            mark[ran..].fill(None);
            st.push((ran > 0).then_some(start));
            marks.push(mark);
        }
        let laps: Vec<Vec<usize>> = (0..=goal)
            .map(|lap| {
                let mut cars: Vec<(usize, f64)> =
                    marks.iter().enumerate().filter_map(|(car, m)| Some((car, m[lap]?))).collect();
                cars.sort_by(|a, b| a.1.total_cmp(&b.1));
                cars.into_iter().map(|(car, _)| car).collect()
            })
            .collect();
        if special == 6 {
            accidents[laps[goal][0]] = Some("内突");
        }
        let finished: Vec<usize> =
            laps[goal].iter().copied().filter(|&car| accidents[car].is_none()).collect();
        let runs = (0..8)
            .map(|car| {
                let order = finished.iter().position(|&c| c == car).map_or(9, |i| i + 1);
                let meters = (race.distance + HANDICAP[car]) as f64;
                let time = marks[car][goal].zip(st[car]).map(|(end, st)| (end - st) * 100.0 / meters);
                Run {
                    date: day.date(),
                    place: day.place,
                    race_no: race.no,
                    situation: day.situation,
                    order,
                    accident: accidents[car],
                    time: time.filter(|_| order < 9),
                    trial: race.trial[car].filter(|_| st[car].is_some()),
                    st: st[car],
                    is_final: day.day_no == 3 && race.no == RACES,
                    voided: false,
                }
            })
            .collect();
        Outcome { runs, laps }
    }

    /// 出走表。過去成績と近況は、その日より前の走だけから数える
    fn program(&self, race: &Race, date: Date, all: &[Race]) -> Value {
        let mut lists: [Map<String, Value>; 8] = Default::default();
        let mut players = Vec::new();
        for (car, &rider) in race.riders.iter().enumerate() {
            let r = &self.riders[rider];
            let past: Vec<&Run> = r.runs.iter().rev().filter(|run| run.date < date).collect();
            let since = |days: i64| date.saturating_sub(days.days());
            let within = |days| past.iter().copied().filter(move |run| run.date >= since(days));
            let rows = |runs: &[&Run]| -> Value { runs.iter().map(|run| past_run(run)).collect() };
            let last10 = &past[..past.len().min(10)];
            let top = |runs: &[&Run], n: usize| runs.iter().filter(|run| run.order <= n).count();

            let track = |code: i64| {
                let runs: Vec<&Run> =
                    past.iter().copied().filter(|run| run.situation == code).take(5).collect();
                let average = mean(runs.iter().map(|run| run.order as f64));
                json!({"aveOrder": average, "raceList": rows(&runs), "rate2": null, "stateCode": 1})
            };
            let pair = |code: i64| {
                let runs: Vec<&Run> = within(180).filter(|run| run.situation == code).collect();
                let (part, all) = (top(&runs, 2), runs.len());
                json!({"rate2": percent(part, all), "ratio": format!("{part}/{all}"), "runCount": all})
            };
            let good = || within(90).filter(|run| run.situation == 0);
            let best = good()
                .filter(|run| run.time.is_some())
                .min_by(|a, b| a.time.unwrap_or(f64::MAX).total_cmp(&b.time.unwrap_or(f64::MAX)));
            let trial = mean(good().filter_map(|run| run.trial));
            let time = mean(good().filter_map(|run| run.time));
            let nth = |n: usize| last10.iter().filter(|run| run.order == n).count();
            let recent = json!({
                "stAve": seconds(mean(within(90).filter_map(|run| run.st)), 2),
                "goodTrackTraialAve": seconds(trial, 2), "goodTrackRaceAve": seconds(time, 3),
                "goodTrackRaceBest": seconds(best.and_then(|run| run.time), 3),
                "goodTrackRaceBestPlace": best.map(|run| place_name(run.place).1),
                "runCount": within(90).count(),
                "winCount": within(90).filter(|run| run.is_final && run.order == 1).count(),
                "advanceFinalCount": within(90).filter(|run| run.is_final).count(),
                "latest10OrderCount": {"1": nth(1), "2": nth(2), "3": nth(3), "ohter": last10.iter().filter(|run| !run.voided).count() - top(last10, 3)}
            });
            // 通算は、作った過去より前の分を足す
            let years = 38 - r.graduation;
            let counts = [1, 2, 3].map(|n| 60 * years + past.iter().filter(|run| run.order == n).count());
            let total = 480 * years + past.len();
            let year: Vec<&&Run> = past.iter().filter(|run| run.date.year() == date.year()).collect();
            let career = json!({
                "countOf1th": counts[0], "countOf2th": counts[1], "countOf3th": counts[2],
                "rate1": percent(counts[0], total), "rate2": percent(counts[0] + counts[1], total),
                "rate3": percent(counts.iter().sum(), total),
                "totalWinCount": years + past.iter().filter(|run| run.is_final && run.order == 1).count(),
                "thisYearWinCount": year.iter().filter(|run| run.is_final && run.order == 1).count(),
                "thisYearAdvanceFinalCount": year.iter().filter(|run| run.is_final).count()
            });
            let values = [
                rows(last10),
                rows(&past[..past.len().min(3)]),
                track(0),
                track(1),
                track(5),
                recent,
                json!({"goodTrackOdds": pair(0), "wetTrackOdds": pair(1)}),
                career,
            ];
            for (list, value) in lists.iter_mut().zip(values) {
                list.insert(r.code.clone(), value);
            }

            let deviation = trial.zip(time).map(|(trial, time)| ((time - trial) * 1000.0).round());
            let another = all.iter().find(|other| other.no != race.no && other.riders.contains(&rider));
            let mut player = json!({
                "carNo": car + 1, "playerCode": r.code, "playerName": r.name, "retireFlag": 0,
                "graduationCode": r.graduation.to_string(), "age": 58 - r.graduation, "rank": self.rank(rider),
                "bikeClass": 1, "bikeName": BIKES[rider % BIKES.len()], "handicap": HANDICAP[car],
                "trialRunTime": seconds(race.trial[car], 2), "trialRetryCode": null, "absent": null,
                "anotherRaceNo": another.map(|other| other.no), "anotherRaceNo2": null,
                "raceDev": deviation.map(|d| format!("{d:03}")),
                "rate2": percent(top(last10, 2), last10.len()), "rate3": percent(top(last10, 3), last10.len())
            });
            merge(&mut player, place(r.home));
            players.push(player);
        }
        let [last10, last3, good, wet, spots, recent, half, career] = lists;
        json!({
            "playerList": players, "latest10List": last10, "latest3List": last3, "latest5GoodTrackList": good,
            "latest5WetTrackList": wet, "latest5SpotsTrackList": spots, "latest90List": recent,
            "latest180List": half, "winList": career, "twicePlayerExist": 0
        })
    }

    fn result(&self, race: &Race, outcome: &Outcome, chance: &[f64]) -> Value {
        let mut order: Vec<usize> = (0..8).collect();
        order.sort_by_key(|&car| (outcome.runs[car].order, car));
        let rows: Vec<Value> = order
            .iter()
            .map(|&car| {
                let (run, r) = (&outcome.runs[car], &self.riders[race.riders[car]]);
                let code = run.accident.map(|name| match name {
                    "欠責" => 120,
                    "内突" => 500,
                    _ => 110,
                });
                json!({
                    "order": run.order, "carNo": car + 1, "playerCode": r.code, "playerName": r.name,
                    "retireFlag": 0, "accidentCode": code, "accidentName": run.accident, "foulCode": null,
                    "raceTime": seconds(run.time, 3), "st": seconds(run.st, 2),
                    "handicap": HANDICAP[car], "traialTime": seconds(run.trial, 2)
                })
            })
            .collect();
        let laps: Vec<Value> = (0..outcome.laps.len())
            .rev()
            .map(|lap| {
                let cars = &outcome.laps[lap];
                let ranks: Vec<Value> = (0..8)
                    .map(|i| {
                        let car = cars.get(i).map_or(String::new(), |car| (car + 1).to_string());
                        json!({"rank": i + 1, "carNo": car})
                    })
                    .collect();
                json!({"lapNo": lap + 1, "rankList": ranks})
            })
            .collect();
        let absent: Vec<usize> = (0..8).filter(|&car| chance[car] == 0.0).map(|car| car + 1).collect();
        let mut refund = payouts(chance, [order[0], order[1], order[2]]);
        refund["absent"] = json!(absent);
        json!({
            "raceResult": rows, "grandNoteList": laps, "refundInfo": refund,
            "warningPlayerList": [], "trialWarningPlayerList": []
        })
    }

    /// 今日は川口の初日。まだ始まっておらず、出走表と朝のオッズだけがある
    fn today(&mut self, now: DateTime) -> Done {
        let today = Day { place: KAWAGUCHI, start: self.today, day_no: 1, situation: 0, night: false };
        let races = self.draw(&today);
        for race in &races {
            let key = RaceKey::new(today.place, self.today, i64::try_from(race.no)?)?;
            let mut program = self.program(race, self.today, &races);
            // 試走はこれから
            for player in program["playerList"].as_array_mut().into_iter().flatten() {
                player["trialRunTime"] = json!("");
            }
            self.store.ingest(&Resource::Info(key), &info(&today, race.no, false), now)?;
            self.store.ingest(&Resource::Program(key), &program, now)?;
            self.store.ingest(&Resource::Odds(key), &odds(&race.chance, now), now)?;
        }

        let listed = |day: Day, more: Value| {
            let mut v = day.meeting();
            merge(&mut v, json!({"cancelFlg": "0", "liveStartTime": "10:00", "liveEndTime": "16:30"}));
            merge(&mut v, more);
            v
        };
        let at = |place, start: Date, day_no| Day { place, start, day_no, situation: 0, night: false };
        let (start, _) = times(1);
        let now_racing = json!({
            "nowRaceNo": 1, "raceName": race_name(1), "distance": 3100, "raceStartTime": clock(start)
        });
        let hold = json!({
            "date": format!("{} 08:30:00", self.today),
            "yesterday": [listed(at(ISESAKI, self.today.saturating_sub(3.days()), 3), json!({}))],
            "today": [listed(at(KAWAGUCHI, self.today, 1), now_racing)],
            "tomorrow": [listed(at(KAWAGUCHI, self.today, 2), json!({}))],
            "next": [listed(at(4, self.today.saturating_add(3.days()), 1), json!({}))]
        });
        self.store.ingest(&Resource::HoldToday, &hold, now)?;

        let recent: Vec<Value> = (0..MEETINGS.len())
            .rev()
            .filter(|&m| MEETINGS[m] == ISESAKI)
            .map(|m| {
                let last = self.last_day(m);
                let days: Vec<Value> = (0..3)
                    .map(|n| json!({"raceDate": last.saturating_sub(n.days()).to_string(), "finalRaceNo": RACES}))
                    .collect();
                let mut v = json!({
                    "title": "見本杯オートレース", "raceList": days, "periodEndDate": last.to_string(),
                    "periodStartDate": last.saturating_sub(2.days()).to_string()
                });
                merge(&mut v, place(ISESAKI));
                v
            })
            .collect();
        self.store.ingest(&Resource::HoldRecent(ISESAKI as u8), &json!(recent), now)?;
        Ok(())
    }

    /// お気に入り(昨日の 12R の3着まで)、メモ、勝者のプロフィール
    fn keep_own_notes(&mut self, now: DateTime) -> Done {
        let yesterday = self.today.saturating_sub(1.day());
        let race = |no| RaceKey::new(ISESAKI, yesterday, no);
        let final_race = self.store.race(&race(12)?)?.ok_or("12R がありません")?;
        for row in final_race.results.iter().take(3) {
            self.store.set_favorite(&row.player_code, true, now)?;
        }
        let winner = &final_race.results[0].player_code;
        let rider = self.riders.iter().find(|r| r.code == *winner).ok_or("勝者がいません")?;
        self.store.ingest(&Resource::Profile(winner.clone()), &profile(rider), now)?;
        self.store.set_memo(&race(12)?, "4周目からの追い上げ。雨の日の走りも見ておきたい。", now)?;
        self.store.set_memo(&race(5)?, "落車のあと、内が空いた。", now)?;
        self.store.set_player_memo(
            winner,
            "ハンデが重くても、後半に伸びてくる。\n斑の日はまだ見ていない。",
            now,
        )?;
        Ok(())
    }
}

/// 3号車がフライング、5号車がスタート戒告、4号車が競走戒告、2号車が再試走
fn note(result: &mut Value) {
    let mut warned = Vec::new();
    for row in result["raceResult"].as_array_mut().into_iter().flatten() {
        match row["carNo"].as_u64() {
            Some(3) => row["foulCode"] = json!("F"),
            Some(5) => row["foulCode"] = json!("W"),
            Some(4) => warned.push(json!({"carNo": 4, "playerName": row["playerName"]})),
            Some(car) if car == RETRIAL as u64 => row["traialRetryCode"] = json!(1),
            _ => {}
        }
    }
    result["warningPlayerList"] = json!(warned);
}

fn merge(base: &mut Value, more: Value) {
    if let (Value::Object(base), Value::Object(more)) = (base, more) {
        base.extend(more);
    }
}

fn place_name(code: i64) -> (&'static str, &'static str) {
    PLACES.iter().find(|p| p.0 == code).map_or(("", ""), |p| (p.1, p.2))
}

fn place(code: i64) -> Value {
    let (key, name) = place_name(code);
    json!({"placeCode": code, "placeKey": key, "placeName": name})
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0.0), |(sum, n), v| (sum + v, n + 1.0));
    (n > 0.0).then_some(sum / n)
}

fn seconds(value: Option<f64>, digits: usize) -> Value {
    value.map_or(Value::Null, |v| json!(format!("{v:.digits$}")))
}

fn percent(part: usize, all: usize) -> Value {
    if all == 0 { Value::Null } else { json!(format!("{:.1}", part as f64 * 100.0 / all as f64)) }
}

/// 発走と締切。0時からの分
fn times(race_no: i64) -> (i64, i64) {
    let start = 15 * 60 + 59 - 30 * (RACES as i64 - race_no);
    (start, start - 2)
}

fn clock(minutes: i64) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

fn race_name(race_no: usize) -> &'static str {
    match race_no {
        12 => "見本杯優勝戦",
        9..=11 => "見本杯準決勝戦",
        _ => "見本杯予選",
    }
}

fn info(day: &Day, race_no: usize, run: bool) -> Value {
    let (start, close) = times(race_no as i64);
    let (weather, temp, humid, road) = match day.situation {
        1 => ("雨", 7.0, 88.0, 8.0),
        5 => ("曇", 8.0, 63.0, 9.0),
        _ => ("晴", 8.0, 41.0, 11.0),
    };
    let mut v = json!({
        "raceNo": race_no, "raceName": race_name(race_no), "distance": day.distance(race_no), "classCode": 1, "finalRaceNo": RACES,
        "raceStartTime": clock(start), "telvoteTime": clock(close),
        "weather": weather, "temp": format!("{temp:.1}"), "humid": format!("{humid:.1}"),
        "roadtemp": format!("{road:.1}"), "situationCode": day.situation,
        "raceWeather": null, "raceTemp": null, "raceHumid": null, "raceRoadtemp": null, "raceSituationCode": null
    });
    if run {
        merge(
            &mut v,
            json!({
                "raceWeather": weather, "raceTemp": format!("{:.1}", temp + 1.0), "raceHumid": format!("{:.1}", humid - 3.0),
                "raceRoadtemp": format!("{:.1}", road + 3.0), "raceSituationCode": day.situation
            }),
        );
    }
    merge(&mut v, day.meeting());
    v
}

fn past_run(run: &Run) -> Value {
    let order = if run.voided && run.accident.is_none() { 0 } else { run.order };
    let mut v = json!({
        "raceDate": run.date.to_string(), "raceNo": run.race_no, "order": order.to_string(),
        "accidentName": run.accident, "materializedName": run.voided.then_some("不成立"), "raceClassCode": 1,
        "raceTime": format!("{:.3}", run.time.unwrap_or(0.0)), "trialTime": format!("{:.2}", run.trial.unwrap_or(0.0)),
        "stTime": seconds(run.st, 2), "situationCode": run.situation, "startedCode": null, "trialRetryCode": null
    });
    merge(&mut v, place(run.place));
    v
}

fn profile(rider: &Rider) -> Value {
    let years = 38 - rider.graduation;
    let wins = |n: usize| 60 * years + rider.runs.iter().filter(|run| run.order == n).count();
    let mut person = json!({
        "playerCode": rider.code, "playerName": rider.name, "playerNameKana": rider.kana,
        "age": 58 - rider.graduation, "graduation": format!("{}期", rider.graduation), "hometown": "見本県",
        "height": "168.0", "weight": "56.0", "motorcycleList": ["ミホン", "ミホン2"], "hobbyList": ["見本づくり"]
    });
    merge(&mut person, place(rider.home));
    json!({
        "profile": person,
        "totalResult": {"winCount": years, "countOf1th": wins(1), "countOf2th": wins(2), "countOf3th": wins(3)},
        "characteristics": {"startPower": "4", "runAlonePower": "3", "catchUpPower": "5", "wetTrackSkill": "3", "course": "2"},
        "attendScheduleList": [], "latest5ResultList": [], "winTitleList": []
    })
}

/// 1着から順に `cars` となる見込み
fn in_order(chance: &[f64], cars: &[usize]) -> f64 {
    let mut left = 1.0;
    let mut p = 1.0;
    for &car in cars {
        p *= chance[car] / left;
        left -= chance[car];
    }
    p
}

fn pairs() -> impl Iterator<Item = [usize; 2]> {
    (0..8).flat_map(|a| (a + 1..8).map(move |b| [a, b]))
}

fn trios() -> impl Iterator<Item = [usize; 3]> {
    pairs().flat_map(|[a, b]| (b + 1..8).map(move |c| [a, b, c]))
}

fn trio(chance: &[f64], [a, b, c]: [usize; 3]) -> f64 {
    [[a, b, c], [a, c, b], [b, a, c], [b, c, a], [c, a, b], [c, b, a]]
        .iter()
        .map(|o| in_order(chance, o))
        .sum()
}

/// 3着までに `cars` がそろって入る見込み
fn in_top3(chance: &[f64], cars: &[usize]) -> f64 {
    trios().filter(|t| cars.iter().all(|c| t.contains(c))).map(|t| trio(chance, t)).sum()
}

/// 賭式と買い目ごとの見込み
fn bets(chance: &[f64]) -> Vec<(&'static str, Vec<Bet>)> {
    let every = || (0..8).map(|a| vec![a]);
    let ordered: Vec<Vec<usize>> =
        (0..8).flat_map(|a| (0..8).filter(move |b| *b != a).map(move |b| vec![a, b])).collect();
    let ordered3 = ordered
        .iter()
        .flat_map(|two| (0..8).filter(|c| !two.contains(c)).map(|c| [two.as_slice(), &[c]].concat()));
    let with = |cars: Vec<usize>, p: f64| (cars, p);
    vec![
        (
            "tns",
            every()
                .map(|c| {
                    let p = in_order(chance, &c);
                    with(c, p)
                })
                .collect(),
        ),
        (
            "fns",
            every()
                .map(|c| {
                    let p = in_top3(chance, &c);
                    with(c, p)
                })
                .collect(),
        ),
        ("rtw", ordered.iter().map(|c| with(c.clone(), in_order(chance, c))).collect()),
        (
            "rfw",
            pairs()
                .map(|[a, b]| with(vec![a, b], in_order(chance, &[a, b]) + in_order(chance, &[b, a])))
                .collect(),
        ),
        (
            "rt3",
            ordered3
                .map(|c| {
                    let p = in_order(chance, &c);
                    with(c, p)
                })
                .collect(),
        ),
        ("rf3", trios().map(|t| with(t.to_vec(), trio(chance, t))).collect()),
        ("wid", pairs().map(|p| with(p.to_vec(), in_top3(chance, &p))).collect()),
    ]
}

/// 売り上げの7割を払い戻すときの倍率
fn price(p: f64) -> f64 {
    (0.7 / p).clamp(1.0, 9999.9)
}

fn odds(chance: &[f64], now: DateTime) -> Value {
    let mut body = json!({"salesInfo": {"updateDate": now.strftime("%Y-%m-%d %H:%M:%S").to_string(), "oldFlg": 1}, "statusCode": 1});
    for (bet, list) in bets(chance) {
        let mut root = json!({});
        for (cars, p) in list {
            let leaf = match (bet, p > 0.0) {
                ("fns" | "wid", true) => {
                    json!({"min": format!("{:.1}", price(p)), "max": format!("{:.1}", price(p) * 1.4)})
                }
                ("fns" | "wid", false) => json!({"min": null, "max": null}),
                (_, true) => json!(format!("{:.1}", price(p))),
                (_, false) => Value::Null,
            };
            let node = cars.iter().fold(&mut root, |node, car| &mut node[(car + 1).to_string()]);
            *node = leaf;
        }
        body[format!("{bet}OddsList")] = root;
        body["salesInfo"][bet] = json!({"salesCount": sales(bet), "returnCount": 0});
    }
    body
}

fn sales(bet: &str) -> u32 {
    match bet {
        "tns" => 2_400,
        "fns" => 900,
        "rtw" => 24_000,
        "rfw" => 8_400,
        "rt3" => 428_000,
        "rf3" => 43_500,
        _ => 3_900,
    }
}

fn payouts(chance: &[f64], top3: [usize; 3]) -> Value {
    let mut body = json!({});
    for (bet, mut list) in bets(chance) {
        list.sort_by(|a, b| b.1.total_cmp(&a.1));
        let hit = |cars: &[usize]| match bet {
            "tns" | "rtw" | "rt3" => top3.starts_with(cars),
            "rfw" => cars.iter().all(|c| top3[..2].contains(c)),
            _ => cars.iter().all(|c| top3.contains(c)),
        };
        let mut rows = Vec::new();
        for (popularity, (cars, p)) in (1..).zip(&list) {
            if !hit(cars) {
                continue;
            }
            let mut row = json!({
                "refund": (price(*p) * 10.0).floor() as i64 * 10, "pop": popularity,
                "refundVotes": ((f64::from(sales(bet)) * p) as i64).to_string()
            });
            if let [car] = cars[..] {
                row["carNo"] = json!(car + 1);
                if bet == "fns" {
                    row["order"] = json!(top3.iter().position(|c| *c == car).map(|i| i + 1));
                }
            } else {
                for (key, car) in ["1thCarNo", "2thCarNo", "3thCarNo"].into_iter().zip(cars) {
                    row[key] = json!(car + 1);
                }
            }
            rows.push(row);
        }
        rows.sort_by_key(|row| row["order"].as_i64());
        body[bet] = json!({"typeCode": 0, "typeName": "通常", "list": rows});
    }
    body
}
