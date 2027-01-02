//! 画面に出す内容を、架空の応答で確かめる。

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use serde_json::{Value, json};
use store::{BetType, PlayerFilter, RaceLine, RunFilter, SearchQuery, SearchRow, Store, Trouble};

fn later() -> DateTime {
    date(2026, 12, 29).at(19, 0, 0, 0)
}

/// 12 月 `d` 日の朝
fn morning(d: i8) -> DateTime {
    day(d).at(8, 0, 0, 0)
}

fn day(d: i8) -> Date {
    date(2026, 12, d)
}

fn key(place: i64, d: i8, race_no: i64) -> RaceKey {
    RaceKey::new(place, day(d), race_no).unwrap()
}

/// 伊勢崎の 12/24〜26 と川口の 12/25。12/26 の 1R は結果まで、2R は出走表だけ
fn store() -> Store {
    let mut s = Store::open_in_memory().unwrap();
    let list = |place: i64, days: &[&str]| {
        let days: Vec<Value> = days.iter().map(|d| json!({"raceDate": d, "finalRaceNo": 12})).collect();
        json!([{"placeCode": place, "periodStartDate": days[0]["raceDate"], "title": "架空開催", "raceList": days}])
    };
    s.ingest(&Resource::HoldRecent(3), &list(3, &["2026-12-24", "2026-12-25", "2026-12-26"]), later())
        .unwrap();
    s.ingest(&Resource::HoldRecent(2), &list(2, &["2026-12-25"]), later()).unwrap();
    let (one, two) = (key(3, 26, 1), key(3, 26, 2));
    s.ingest(&Resource::Info(one), &fixtures::info(&one), later()).unwrap();
    s.ingest(&Resource::Program(one), &fixtures::program(&one), later()).unwrap();
    s.ingest(&Resource::Result(one), &fixtures::result(&one), later()).unwrap();
    s.ingest(&Resource::Program(two), &fixtures::program(&two), later()).unwrap();
    s
}

fn names(days: &[store::DayRow]) -> Vec<(i64, &str)> {
    days.iter().map(|d| (d.place, &d.date[5..])).collect()
}

#[test]
fn days_are_listed_from_the_newest() {
    let s = store();
    let all = s.days(None, "2026-12").unwrap();
    assert_eq!(names(&all), [(3, "12-26"), (2, "12-25"), (3, "12-25"), (3, "12-24")]);
    let d = &all[0];
    assert_eq!((d.races, d.results, d.final_race_no, d.day_no), (2, 1, Some(12), Some(3)));
    assert_eq!((d.grade_name.as_deref(), d.first_start.as_deref()), (Some("普通開催"), Some("10:56")));
    assert_eq!((all[1].races, all[1].results), (0, 0), "一覧にあるだけの日");
    assert_eq!(names(&s.days(Some(2), "2026-12").unwrap()), [(2, "12-25")]);
    assert_eq!(names(&s.days(None, "2026-11").unwrap()), []);
}

#[test]
fn days_are_grouped_by_month() {
    let mut s = store();
    let old = RaceKey::new(3, date(2026, 11, 30), 1).unwrap();
    s.ingest(&Resource::Result(old), &fixtures::result(&old), later()).unwrap();
    let months = |place| -> Vec<_> {
        let months = s.day_months(place).unwrap();
        months.into_iter().map(|m| (m.month, m.count, m.dates)).collect()
    };
    let month = |m: &str, count: usize, dates: &[&str]| {
        (m.to_owned(), count, dates.iter().map(|d| format!("{m}-{d}")).collect::<Vec<_>>())
    };
    let december = month("2026-12", 4, &["26", "25", "24"]);
    assert_eq!(months(None), [december, month("2026-11", 1, &["30"])], "同じ日の2場は、2と数える");
    assert_eq!(months(Some(2)), [month("2026-12", 1, &["25"])]);
    assert_eq!(names(&s.days(None, "2026-11").unwrap()), [(3, "11-30")]);
}

#[test]
fn a_day_knows_its_races_and_neighbours() {
    let s = store();
    let d = s.day(3, day(26)).unwrap().unwrap();
    let races: Vec<_> = d.races.iter().map(|r| (r.race_no, r.has_result)).collect();
    assert_eq!(races, [(1, true), (2, false)]);
    let place_of = |k: &Option<store::DayKey>| k.as_ref().map(|k| (k.place, k.date[5..].to_owned()));
    assert_eq!((place_of(&d.prev), place_of(&d.next)), (Some((3, "12-25".into())), None));
    // 同じ日は場の順に並ぶ
    let d = s.day(3, day(25)).unwrap().unwrap();
    assert_eq!(
        (place_of(&d.prev), place_of(&d.next)),
        (Some((2, "12-25".into())), Some((3, "12-26".into())))
    );
    assert_eq!(s.day(6, day(26)).unwrap(), None);
}

#[test]
fn today_ignores_what_was_fetched_yesterday() {
    let mut s = store();
    let body = json!({"today": [{"placeCode": 3, "periodStartDate": "2026-12-28", "paragraphday": 2,
        "nowRaceNo": 4, "raceName": "架空特別", "distance": 3100, "liveStartTime": "10:30", "liveEndTime": "16:30"}],
        "tomorrow": [{"placeCode": 2, "periodStartDate": "2026-12-30", "paragraphday": 1}],
        "next": [{"placeCode": 2, "periodStartDate": "2026-12-30"}, {"placeCode": 4, "periodStartDate": "2027-01-02"}]});
    let list = Resource::HoldToday;
    s.ingest(&list, &body, day(29).at(9, 0, 0, 0)).unwrap();

    let today = s.today(morning(29)).unwrap();
    assert_eq!(today.checked_at.as_deref(), Some("2026-12-29T09:00:00"));
    let m = &today.meetings[..];
    assert_eq!((m.len(), m[0].day.place, m[0].day.day_no), (1, 3, Some(2)));
    assert_eq!((m[0].next.clone(), m[0].finished), (None, false), "時刻がまだ分からない");
    assert_eq!(m[0].live_start_time.as_deref(), Some("10:30"));

    let tomorrow = s.today(morning(30)).unwrap();
    assert_eq!((tomorrow.checked_at, tomorrow.meetings.len()), (None, 0));
    let coming = |list: &[store::ComingRow]| -> Vec<_> {
        list.iter().map(|c| (c.place, c.period_start.clone(), c.day_no)).collect()
    };
    assert_eq!(coming(&today.tomorrow), [(2, "2026-12-30".to_owned(), Some(1))]);
    assert_eq!(coming(&today.next), [(4, "2027-01-02".to_owned(), None)]);
    assert_eq!((tomorrow.tomorrow, tomorrow.next), (vec![], vec![]), "きのうの「明日」は使わない");
    // 一覧を確かめていなくても、集めてある日は出す
    let saved = s.today(morning(26)).unwrap();
    assert_eq!((saved.meetings.len(), saved.meetings[0].live_start_time.clone()), (1, None));
}

#[test]
fn the_newest_collected_days_are_offered_before_today_is_checked() {
    let mut s = store();
    let recent = |s: &Store, d| -> Vec<(i64, String, i64)> {
        let days = s.today(morning(d)).unwrap().recent;
        days.into_iter().map(|d| (d.place, d.date[5..].to_owned(), d.races)).collect()
    };
    assert_eq!(recent(&Store::open_in_memory().unwrap(), 29), []);
    // 一覧にあるだけで、レースを集めていない日は出さない
    assert_eq!(recent(&s, 29), [(3, "12-26".to_owned(), 2)]);
    assert_eq!(recent(&s, 26), [], "今日の分は、本日の開催に出る");
    // レース情報だけの日は、開いても着順も出走表もない
    let only_info = key(5, 28, 1);
    s.ingest(&Resource::Info(only_info), &fixtures::info(&only_info), later()).unwrap();
    for (place, d) in [(2, 20), (4, 27), (2, 27), (3, 21), (6, 22), (3, 29)] {
        let race = key(place, d, 1);
        s.ingest(&Resource::Result(race), &fixtures::result(&race), later()).unwrap();
    }
    let days: Vec<_> = recent(&s, 29).into_iter().map(|(place, date, _)| (place, date)).collect();
    let expected = [(2, "12-27"), (4, "12-27"), (3, "12-26"), (6, "12-22"), (3, "12-21")];
    assert_eq!(days, expected.map(|(place, date)| (place, date.to_owned())), "新しい5日分");
}

/// 2R までの時刻を集めた伊勢崎 12/26。最終は 2R
fn on_the_day() -> Store {
    let mut s = Store::open_in_memory().unwrap();
    for (no, start, close) in [(1, "10:56", "10:54"), (2, "11:25", "11:23")] {
        let mut info = fixtures::info(&key(3, 26, no));
        (info["raceStartTime"], info["telvoteTime"]) = (json!(start), json!(close));
        info["finalRaceNo"] = json!(2);
        s.ingest(&Resource::Info(key(3, 26, no)), &info, day(26).at(9, 0, 0, 0)).unwrap();
    }
    s
}

/// 「本日の開催」の応答。伊勢崎の `race_no` と、飯塚の 3R の発走と締切を持つ
fn hold(race_no: i64, start: &str, close: &str) -> Value {
    json!({"today": [{"placeCode": 3, "periodStartDate": "2026-12-24", "paragraphday": 3, "raceName": "後の名前",
        "nowRaceNo": race_no, "raceStartTime": start, "telvoteTime": close, "distance": 3100},
        {"placeCode": 5, "periodStartDate": "2026-12-26", "paragraphday": 1, "nowRaceNo": 3,
        "raceStartTime": "23:30", "telvoteTime": "23:28"}]})
}

#[test]
fn the_next_race_follows_the_clock() {
    let mut s = on_the_day();
    let next = |s: &Store, h, m| {
        let meeting = s.today(day(26).at(h, m, 0, 0)).unwrap().meetings.remove(0);
        (meeting.next.map(|n| (n.race_no, n.start_at[11..16].to_owned(), n.saved)), meeting.finished)
    };
    assert_eq!(next(&s, 10, 55), (Some((1, "10:56".into(), true)), false));
    assert_eq!(next(&s, 10, 56), (Some((2, "11:25".into(), true)), false), "発走したら次へ");
    assert_eq!(next(&s, 11, 25), (None, true), "最終レースが発走した");

    // 後から確かめた「本日の開催」で、2R が3分遅くなっていた
    s.ingest(&Resource::HoldToday, &hold(2, "11:28", "11:26"), day(26).at(11, 0, 0, 0)).unwrap();
    assert_eq!(next(&s, 11, 26), (Some((2, "11:28".into(), true)), false));
    assert_eq!(next(&s, 11, 28), (None, true), "ほかの場の時刻は混ざらない");
    let race = s.race(&key(3, 26, 2)).unwrap().unwrap();
    assert_eq!((race.start_time.as_deref(), race.vote_close_time.as_deref()), (Some("11:28"), Some("11:26")));
    assert_eq!(race.times_checked_at.as_deref(), Some("2026-12-26T11:00:00"));
    assert_eq!(race.race_name.as_deref(), Some("架空特別"));
    let tabs = s.day(3, day(26)).unwrap().unwrap().races;
    assert_eq!(tabs[1].start_time.as_deref(), Some("11:28"), "一覧にも、同じ時刻を出す");

    // その後にレース情報を取り直したら、そちらを使う
    s.ingest(&Resource::Info(key(3, 26, 2)), &fixtures::info(&key(3, 26, 2)), day(26).at(11, 5, 0, 0))
        .unwrap();
    assert_eq!(s.race(&key(3, 26, 2)).unwrap().unwrap().start_time.as_deref(), Some("10:56"));
}

#[test]
fn a_race_known_only_from_the_list_of_today_can_be_next() {
    let mut s = Store::open_in_memory().unwrap();
    s.ingest(&Resource::HoldToday, &hold(4, "12:10", "12:08"), day(26).at(12, 0, 0, 0)).unwrap();
    let at = |h, m| s.today(day(26).at(h, m, 0, 0)).unwrap().meetings.remove(0);
    let next = at(12, 9).next.unwrap();
    assert_eq!((next.race_no, next.saved, next.close_at.as_deref()), (4, false, Some("2026-12-26T12:08:00")));
    assert_eq!(next.checked_at.as_deref(), Some("2026-12-26T12:00:00"));
    // 5R があるかどうかは分からないので、終わったとは言わない
    let later = at(12, 10);
    assert_eq!((later.next, later.finished), (None, false));
}

#[test]
fn alerts_become_due_before_the_vote_closes() {
    let mut s = on_the_day();
    let at = |h, m, sec| day(26).at(h, m, sec, 0);
    let (one, two) = (key(3, 26, 1), key(3, 26, 2));
    assert!(s.add_alert(&two, at(9, 0, 0)).unwrap() && s.add_alert(&one, at(9, 0, 0)).unwrap());
    let numbers = |rows: Vec<store::AlertRow>| rows.iter().map(|r| r.race_no).collect::<Vec<_>>();
    assert_eq!(numbers(s.alerts(at(9, 0, 0)).unwrap()), [1, 2], "締切の早い順");

    // 1R の締切は 10:54。初めは5分前
    let due = |s: &Store, t| numbers(s.due_alerts(t).unwrap());
    assert_eq!(due(&s, at(10, 48, 59)), [0; 0]);
    assert_eq!(due(&s, at(10, 49, 0)), [1]);
    assert_eq!(due(&s, at(10, 53, 59)), [1]);
    assert_eq!(due(&s, at(10, 54, 0)), [0; 0], "締め切った後では遅い");
    s.mark_alerted(&one, at(10, 49, 0)).unwrap();
    assert_eq!(due(&s, at(10, 50, 0)), [0; 0], "知らせるのは1回だけ");
    assert_eq!(s.alerts(at(10, 50, 0)).unwrap()[0].notified_at.as_deref(), Some("2026-12-26T10:49:00"));

    // 締切が遅くなれば、知らせる時刻も遅くなる
    s.ingest(&Resource::HoldToday, &hold(2, "11:28", "11:26"), at(11, 0, 0)).unwrap();
    assert_eq!((due(&s, at(11, 20, 59)), due(&s, at(11, 21, 0))), (vec![], vec![2]));
    assert!(s.set_alert_minutes(10).unwrap());
    assert_eq!(due(&s, at(11, 16, 0)), [2]);
    assert!(!s.set_alert_minutes(7).unwrap());
    assert_eq!(s.alert_minutes().unwrap(), 10, "選べない値では変えない");

    s.remove_alert(&two).unwrap();
    assert_eq!((due(&s, at(11, 16, 0)), numbers(s.alerts(at(11, 16, 0)).unwrap())), (vec![], vec![1]));
}

#[test]
fn an_alert_is_given_again_when_the_race_is_put_off() {
    let mut s = on_the_day();
    let at = |h, m| day(26).at(h, m, 0, 0);
    let one = key(3, 26, 1);
    assert!(s.add_alert(&one, at(9, 0)).unwrap());
    let due = |s: &Store, t| s.due_alerts(t).unwrap().len();
    let told = |s: &Store| s.alerts(at(10, 50)).unwrap()[0].notified_at.clone();
    // 締切 10:54 の5分前に知らせた
    s.mark_alerted(&one, at(10, 49)).unwrap();
    let put_off = |s: &mut Store, start: &str, close: &str| {
        s.ingest(&Resource::HoldToday, &hold(1, start, close), at(10, 50)).unwrap();
    };
    put_off(&mut s, "10:58", "10:56");
    assert_eq!((due(&s, at(10, 51)), told(&s).is_some()), (0, true), "2分の遅れでは、知らせ直さない");
    put_off(&mut s, "11:20", "11:18");
    assert_eq!(told(&s), None, "まだ知らせていないのと同じ");
    assert_eq!((due(&s, at(11, 12)), due(&s, at(11, 13))), (0, 1));
    s.mark_alerted(&one, at(11, 13)).unwrap();
    assert_eq!(due(&s, at(11, 14)), 0);
    // 早くなったときは、もう知らせてある
    put_off(&mut s, "11:16", "11:14");
    assert_eq!((due(&s, at(11, 13)), told(&s).is_some()), (0, true));
}

#[test]
fn alerts_are_listed_by_closing_time_across_places() {
    let mut s = on_the_day();
    let kawaguchi = key(2, 26, 1);
    let mut info = fixtures::info(&kawaguchi);
    (info["raceStartTime"], info["telvoteTime"]) = (json!("11:10"), json!("11:08"));
    s.ingest(&Resource::Info(kawaguchi), &info, day(26).at(9, 0, 0, 0)).unwrap();
    for race in [kawaguchi, key(3, 26, 2), key(3, 26, 1)] {
        assert!(s.add_alert(&race, day(26).at(9, 0, 0, 0)).unwrap());
    }
    let rows = s.alerts(day(26).at(9, 0, 0, 0)).unwrap();
    assert_eq!(rows.iter().map(|r| (r.place, r.race_no)).collect::<Vec<_>>(), [(3, 1), (2, 1), (3, 2)]);
}

#[test]
fn only_races_still_open_can_be_chosen_for_an_alert() {
    let mut s = on_the_day();
    let at = |d, h, m| day(d).at(h, m, 0, 0);
    assert!(!s.add_alert(&key(3, 26, 1), at(26, 10, 54)).unwrap(), "締め切った");
    assert!(!s.add_alert(&key(3, 26, 3), at(26, 9, 0)).unwrap(), "締切の時刻が分からない");
    assert!(s.add_alert(&key(3, 26, 1), at(26, 10, 53)).unwrap());
    // 選び直しても、知らせたことは忘れない
    s.mark_alerted(&key(3, 26, 1), at(26, 10, 53)).unwrap();
    assert!(s.add_alert(&key(3, 26, 1), at(26, 10, 53)).unwrap());
    assert_eq!(s.due_alerts(at(26, 10, 53)).unwrap(), []);
    // きのうの分は出さず、次に選んだときに消す
    assert_eq!(s.alerts(at(27, 9, 0)).unwrap(), []);
    let tomorrow = key(3, 27, 1);
    s.ingest(&Resource::Info(tomorrow), &fixtures::info(&tomorrow), at(27, 9, 0)).unwrap();
    assert!(s.add_alert(&tomorrow, at(27, 9, 0)).unwrap());
    assert_eq!(s.alerts(at(26, 9, 0)).unwrap().len(), 1);
}

#[test]
fn a_partial_result_is_not_counted_as_finished() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut partial = fixtures::result(&race);
    fixtures::make_partial(&mut partial);
    let mut state = |body: &Value, d, h| {
        s.ingest(&Resource::Result(race), body, day(d).at(h, 0, 0, 0)).unwrap();
        let r = s.race(&race).unwrap().unwrap();
        (r.partial, r.results.len(), s.day(3, day(26)).unwrap().unwrap().day.results)
    };
    assert_eq!(state(&partial, 26, 12), (true, 3, 0));
    assert_eq!(state(&fixtures::result(&race), 26, 13), (false, 8, 1));
    assert_eq!(state(&partial, 27, 9), (false, 3, 1), "開催日より後なら、それで確定");
    let mut entries = fixtures::program(&race);
    for car in 3..8 {
        entries["playerList"][car]["absent"] = json!(1);
    }
    s.ingest(&Resource::Program(race), &entries, day(26).at(14, 0, 0, 0)).unwrap();
    // 4号車から後ろは欠車
    let mut finish = |cars: &[i64]| {
        let rows: Vec<Value> = cars
            .iter()
            .map(|car| {
                json!({"carNo": car, "playerCode": format!("{car:04}"), "playerName": "架空", "order": car, "raceTime": "3.4"})
            })
            .collect();
        s.ingest(&Resource::Result(race), &json!({"raceResult": rows}), day(26).at(14, 0, 0, 0)).unwrap();
        s.race(&race).unwrap().unwrap().partial
    };
    assert!(finish(&[1, 2]), "3号車がいない");
    assert!(!finish(&[1, 2, 3]), "欠車の行はなくてもよい");
    assert!(!s.race(&key(3, 26, 2)).unwrap().unwrap().partial, "結果がない");
}

#[test]
fn favorites_riding_today_or_tomorrow_are_listed() {
    let s = store();
    assert_eq!(s.today(morning(26)).unwrap().favorites, None, "お気に入りがない");
    let [first, last] = {
        let entries = s.race(&key(3, 26, 1)).unwrap().unwrap().entries;
        [entries[0].player_code.clone(), entries[7].player_code.clone()]
    };
    s.set_favorite(&last, true, later()).unwrap();
    s.set_favorite(&first, true, later()).unwrap();
    let runs = |d| s.today(morning(d)).unwrap().favorites.unwrap();
    let short: Vec<_> = runs(26).iter().map(|r| (r.race_no, r.car_no, r.has_result)).collect();
    // 発走時刻が分からない 2R は後ろ
    assert_eq!(short, [(1, 1, true), (1, 8, true), (2, 1, false), (2, 8, false)]);
    let run = &runs(26)[0];
    let result = s.race(&key(3, 26, 1)).unwrap().unwrap().results;
    let order = result.iter().find(|r| r.player_code == first).unwrap().finish_order;
    assert_eq!((run.finish_order, run.start_time.as_deref()), (order, Some("10:56")));
    // 締切は、知らせに足せるものだけに入る
    let close = |d| runs(d).iter().map(|r| r.close_at.clone()).collect::<Vec<_>>();
    let known = Some("2026-12-26T10:54:00".to_owned());
    assert_eq!(close(26), [known.clone(), known, None, None]);
    assert_eq!(close(25), close(26), "明日の分");
    assert_eq!((runs(24), runs(27)), (vec![], vec![]));
}

#[test]
fn a_favorite_shows_the_same_deadline_as_the_alert() {
    let mut s = on_the_day();
    let two = key(3, 26, 2);
    s.ingest(&Resource::Program(two), &fixtures::program(&two), day(25).at(20, 0, 0, 0)).unwrap();
    let rider = s.race(&two).unwrap().unwrap().entries[0].player_code.clone();
    s.set_favorite(&rider, true, later()).unwrap();
    assert!(s.add_alert(&two, day(26).at(9, 0, 0, 0)).unwrap());
    // 後から確かめた「本日の開催」で、2R が3分遅くなっていた
    s.ingest(&Resource::HoldToday, &hold(2, "11:28", "11:26"), day(26).at(11, 0, 0, 0)).unwrap();
    let now = day(26).at(11, 1, 0, 0);
    let runs = s.today(now).unwrap().favorites.unwrap();
    let run = runs.iter().find(|r| r.race_no == 2).unwrap();
    assert_eq!(
        (run.start_time.as_deref(), run.close_at.as_deref()),
        (Some("11:28"), Some("2026-12-26T11:26:00"))
    );
    assert_eq!(run.close_at, s.alerts(now).unwrap()[0].close_at);

    // 前の日の「本日の開催」にある 2R は、その日のもので、明日の 2R ではない
    let mut s = Store::open_in_memory().unwrap();
    let evening = |h| day(25).at(h, 0, 0, 0);
    s.ingest(&Resource::Info(two), &fixtures::info(&two), evening(18)).unwrap();
    s.ingest(&Resource::Program(two), &fixtures::program(&two), evening(18)).unwrap();
    s.ingest(&Resource::HoldToday, &hold(2, "19:28", "19:26"), evening(19)).unwrap();
    s.set_favorite(&rider, true, evening(19)).unwrap();
    let tomorrow = &s.today(evening(19)).unwrap().favorites.unwrap()[0];
    assert_eq!((tomorrow.date.as_str(), tomorrow.race_no), ("2026-12-26", 2));
    assert_eq!(tomorrow.close_at.as_deref(), Some("2026-12-26T10:54:00"));
}

#[test]
fn favorites_and_player_memos_are_shown_with_the_race_and_the_meeting() {
    let s = store();
    let marks = |s: &Store| {
        let entries = s.race(&key(3, 26, 1)).unwrap().unwrap().entries;
        let marks = entries.into_iter().filter(|e| e.favorite || e.player_memo.is_some());
        marks.map(|e| (e.player_code, e.favorite, e.player_memo)).collect::<Vec<_>>()
    };
    let in_meeting = |s: &Store| {
        let riders = s.meeting(3, day(26), later()).unwrap().unwrap().riders;
        riders.into_iter().filter(|r| r.favorite).map(|r| r.code).collect::<Vec<_>>()
    };
    assert_eq!((marks(&s), in_meeting(&s)), (vec![], vec![]));
    s.set_favorite("0002", true, later()).unwrap();
    s.set_player_memo("0002", "内が得意", later()).unwrap();
    s.set_player_memo("0005", "1行目\n2行目", later()).unwrap();
    s.set_memo(&key(3, 26, 1), "レースのメモ", later()).unwrap();
    let both = [
        ("0002".to_owned(), true, Some("内が得意".to_owned())),
        ("0005".to_owned(), false, Some("1行目\n2行目".to_owned())),
    ];
    assert_eq!((marks(&s), in_meeting(&s)), (both.to_vec(), vec!["0002".to_owned()]));
    s.set_favorite("0002", false, later()).unwrap();
    s.set_player_memo("0005", " ", later()).unwrap();
    assert_eq!(marks(&s), [("0002".to_owned(), false, Some("内が得意".to_owned()))]);
}

#[test]
fn a_race_shows_everything_that_was_saved() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut result = fixtures::result(&race);
    // 1着だった4号車を事故にする
    fixtures::add_accident(&mut result, 0);
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    let mut odds = fixtures::odds();
    odds["salesInfo"]["tns"] = json!({"salesCount": 226});
    s.ingest(&Resource::Odds(race), &odds, later()).unwrap();
    s.set_memo(&race, "覚え書き", later()).unwrap();

    let r = s.race(&race).unwrap().unwrap();
    assert_eq!((r.race_name.as_deref(), r.start_time.as_deref()), (Some("架空特別"), Some("10:56")));
    assert_eq!((r.before.temp, r.at_start.temp, r.at_start.situation), (Some(2.0), Some(5.0), Some(5)));
    assert_eq!(r.before_checked_at.as_deref(), Some("2026-12-29T19:00:00"));
    assert_eq!(r.entries.iter().map(|e| e.car_no).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!((r.entries[0].player_name.as_str(), r.entries[0].trial_ms), ("架空　一郎", Some(3410)));

    let order: Vec<_> = r.results.iter().map(|x| (x.finish_order, x.car_no)).collect();
    assert_eq!(order[0], (Some(2), 5));
    assert_eq!(order[7], (None, 4), "着のない選手は最後");
    assert_eq!((r.results[0].trial_ms, r.results[0].bike_name.as_deref()), (Some(3450), Some("カクウ")));

    let bets: Vec<_> = r.payouts.iter().map(|p| p.bet_type.as_str()).collect();
    assert_eq!(bets, ["tns", "fns", "fns", "fns", "rtw", "rfw", "rt3", "rf3", "wid", "wid", "wid"]);

    let view = r.odds.unwrap();
    let counts: Vec<_> = view.bets.iter().map(|b| (b.bet_type, b.odds.len(), b.votes)).collect();
    assert_eq!(counts[0], ("tns", 8, Some(226)));
    assert_eq!(counts[4], ("rt3", 336, None));
    assert_eq!((view.checked_at.as_str(), r.memo.as_deref()), ("2026-12-29T19:00:00", Some("覚え書き")));

    let two = s.race(&key(3, 26, 2)).unwrap().unwrap();
    assert_eq!((two.entries.len(), two.results.len(), two.odds.is_none()), (8, 0, true));
    assert_eq!(s.race(&key(3, 26, 3)).unwrap(), None);
}

#[test]
fn the_newest_odds_are_shown() {
    let mut s = store();
    let race = key(3, 26, 1);
    for (hour, win) in [(10, "9.9"), (11, "1.5")] {
        let body = json!({"tnsOddsList": {"1": win}});
        s.ingest(&Resource::Odds(race), &body, day(26).at(hour, 0, 0, 0)).unwrap();
    }
    let odds = s.race(&race).unwrap().unwrap().odds.unwrap();
    assert_eq!((odds.checked_at.as_str(), odds.bets[0].odds[0].low), ("2026-12-26T11:00:00", Some(1.5)));
}

#[test]
fn fouls_warnings_and_retrials_are_kept_for_each_rider() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut program = fixtures::program(&race);
    program["playerList"][1]["trialRetryCode"] = json!(1);
    // 欠車の選手は 5。再試走ではない
    program["playerList"][5]["trialRetryCode"] = json!(5);
    s.ingest(&Resource::Program(race), &program, later()).unwrap();
    let mut result = fixtures::result(&race);
    // 先頭でゴールした4号車と、3番目の7号車に着がない
    fixtures::add_accident(&mut result, 0);
    fixtures::add_accident(&mut result, 2);
    fixtures::add_warning(&mut result, 8);
    result["raceResult"][1]["foulCode"] = json!("F");
    s.ingest(&Resource::Result(race), &result, later()).unwrap();

    let r = s.race(&race).unwrap().unwrap();
    let order: Vec<_> = r.results.iter().map(|x| (x.finish_order, x.car_no)).collect();
    assert_eq!(order[0], (Some(2), 5));
    assert_eq!(order[6..], [(None, 4), (None, 7)], "着のない選手が2人いても、両方とも最後に出す");
    let cars = |test: fn(&store::ResultView) -> bool| -> Vec<i64> {
        r.results.iter().filter(|x| test(x)).map(|x| x.car_no).collect()
    };
    assert_eq!(cars(|x| x.foul_code.as_deref() == Some("F")), [5]);
    assert_eq!(cars(|x| x.warned), [8]);
    assert_eq!(cars(|x| x.retrial), [2]);
    assert_eq!(r.entries.iter().filter(|e| e.retrial).map(|e| e.car_no).collect::<Vec<_>>(), [2]);
    assert_eq!((r.laps[0].car_no, r.laps[0].ranks[6]), (4, Some(1)), "ゴールした順は、着がなくても残す");
}

/// 形は、2026-12-25 と 2026-10-24 の実際の応答と同じ
#[test]
fn a_race_that_did_not_stand_is_shown_as_such_everywhere() {
    let mut s = store();
    s.set_favorite("0001", true, later()).unwrap();
    let race = key(3, 26, 1);
    let mut program = fixtures::program(&race);
    fixtures::mark_all_absent(&mut program);
    s.ingest(&Resource::Program(race), &program, later()).unwrap();
    // 結果がまだなくても、全員に付いた印は欠車とみなさない
    assert!(s.race(&race).unwrap().unwrap().entries.iter().all(|e| !e.absent));

    let before = s.player("0001", &RunFilter::default(), None).unwrap().unwrap();
    let mut result = fixtures::result(&race);
    // 0001 は8着だった。事故が付いていても、成績に数えない
    fixtures::add_accident(&mut result, 7);
    fixtures::make_void(&mut result);
    s.ingest(&Resource::Result(race), &result, later()).unwrap();

    let r = s.race(&race).unwrap().unwrap();
    assert!(r.voided && !r.partial);
    assert_eq!((r.results.len(), r.laps.len(), r.payouts.len()), (8, 0, 0));
    assert!(r.entries.iter().all(|e| !e.absent));

    let after = s.player("0001", &RunFilter::default(), None).unwrap().unwrap();
    assert_eq!(after.stats.runs, before.stats.runs - 1);
    assert_eq!(after.stats.accidents, before.stats.accidents);
    assert_eq!(after.pace, []);
    let run = &after.history.rows[0];
    assert_eq!((&run.date[..], run.accident_name.as_deref()), ("2026-12-26", Some("落車")));
    assert!(run.voided && !run.counted);
    assert!(after.history.rows[1..].iter().all(|r| !r.voided));

    let line = &s.day(3, day(26)).unwrap().unwrap().races[0];
    assert!(line.voided && line.has_result && line.top.is_empty() && line.payouts.is_empty());
    let page = s.search(&SearchQuery { player: Some("0001".into()), ..SearchQuery::default() }).unwrap();
    assert!(page.rows[0].voided);
    let met = s.compare(["0001", "0002"], &RunFilter::default()).unwrap().unwrap().met;
    assert!(met.iter().all(|[a, _]| a.date != "2026-12-26"), "{met:?}");
    let rider = |s: &Store| {
        let riders = s.meeting(3, day(26), later()).unwrap().unwrap().riders;
        riders.into_iter().find(|r| r.code == "0001").unwrap().runs.pop().unwrap()
    };
    assert!(rider(&s).voided);
    let favorite = &s.today(morning(26)).unwrap().favorites.unwrap()[0];
    assert!(favorite.voided && favorite.has_result && !favorite.absent);

    // 取り直して成立していれば、元に戻る
    s.ingest(&Resource::Result(race), &fixtures::result(&race), later()).unwrap();
    assert!(!s.race(&race).unwrap().unwrap().voided && !rider(&s).voided);
}

#[test]
fn laps_are_lined_up_by_car() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut result = fixtures::result(&race);
    // 8号車は4周目から、7号車は6周目から順位が付かない。応答は、ゴールから1周目へ逆に並んでいる
    for lap in result["grandNoteList"].as_array_mut().unwrap() {
        let no = lap["lapNo"].as_i64().unwrap();
        lap["rankList"].as_array_mut().unwrap().retain(|p| {
            let car = p["carNo"].as_str().unwrap();
            !(car == "8" && no >= 4 || car == "7" && no >= 6)
        });
    }
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    let laps = s.race(&race).unwrap().unwrap().laps;
    // 架空の応答は、6周目までは車番の順、ゴールは結果の順
    assert_eq!(laps[0].car_no, 4);
    assert_eq!(laps[0].ranks, [4, 4, 4, 4, 4, 4, 1].map(Some));
    let cars: Vec<_> = laps.iter().map(|l| l.car_no).collect();
    assert_eq!(cars[6..], [7, 8], "先に消えた車ほど後ろ");
    assert_eq!(laps[6].ranks, [Some(7), Some(7), Some(7), Some(7), Some(7), None, None]);
    assert_eq!(laps[7].ranks, [Some(8), Some(8), Some(8), None, None, None, None]);

    assert!(s.race(&key(3, 26, 2)).unwrap().unwrap().laps.is_empty());
}

/// 時刻、最初からの秒数、締切後か
type Point = (String, i64, bool);
/// 車番と、時点ごとの単勝
type Line = (i64, Vec<Option<f64>>);

fn odds_history(s: &Store, race: &RaceKey) -> (Vec<Point>, Vec<Line>) {
    let h = s.race(race).unwrap().unwrap().odds_history;
    (
        h.points.into_iter().map(|p| (p.at[5..].to_owned(), p.elapsed_s, p.closed)).collect(),
        h.lines.into_iter().map(|l| (l.cars[0], l.low)).collect(),
    )
}

#[test]
fn odds_are_followed_until_the_vote_closes() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut fetch = |d: i8, h: i8, m: i8, win: Value| {
        s.ingest(&Resource::Odds(race), &json!({"tnsOddsList": win}), day(d).at(h, m, 0, 0)).unwrap();
    };
    fetch(26, 10, 0, json!({"1": "9.9", "2": "2.0", "3": "0.0"}));
    // 同じ内容を2回確かめた。推移には最後に見た時刻だけを足す
    fetch(26, 10, 10, json!({"1": "9.9", "2": "2.0", "3": "0.0"}));
    fetch(26, 10, 20, json!({"1": "9.9", "2": "2.0", "3": "0.0"}));
    // 2号車が欠車になった
    fetch(26, 10, 53, json!({"1": "1.5", "3": "4.0"}));
    // 投票の締切は 10:54。締切後は最後の1つだけ
    fetch(26, 10, 54, json!({"1": "1.4", "3": "4.1"}));
    fetch(26, 11, 30, json!({"1": "1.3", "3": "4.2"}));
    fetch(27, 9, 0, json!({"1": "1.3", "3": "4.2"}));
    let (points, cars) = odds_history(&s, &race);
    let points: Vec<_> = points.iter().map(|(at, s, closed)| (at.as_str(), *s, *closed)).collect();
    assert_eq!(
        points,
        [
            ("12-26T10:00:00", 0, false),
            ("12-26T10:20:00", 1200, false),
            ("12-26T10:53:00", 3180, false),
            ("12-27T09:00:00", 82800, true)
        ]
    );
    assert_eq!(
        cars,
        [
            (1, vec![Some(9.9), Some(9.9), Some(1.5), Some(1.3)]),
            (2, vec![Some(2.0), Some(2.0), None, None]),
            (3, vec![None, None, Some(4.0), Some(4.2)]),
        ]
    );
}

#[test]
fn every_bet_type_can_be_followed() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut fetch = |h: i8, m: i8, exacta: Value, wide: Value| {
        let body =
            json!({"tnsOddsList": {"1": "2.0"}, "rtwOddsList": {"1": exacta}, "widOddsList": {"1": wide}});
        s.ingest(&Resource::Odds(race), &body, day(26).at(h, m, 0, 0)).unwrap();
    };
    fetch(10, 0, json!({"2": "9.9", "3": "0.0"}), json!({"2": {"min": "1.5", "max": "2.5"}}));
    // 3号車が欠車になった
    fetch(10, 30, json!({"2": "8.8", "3": null}), json!({"2": {"min": "1.4", "max": "2.4"}}));
    fetch(11, 0, json!({"2": "7.7", "3": null}), json!({"2": {"min": "1.3", "max": "2.3"}}));
    let read = |bet| {
        let h = s.odds_history(&race, bet).unwrap();
        assert_eq!(h.points, s.race(&race).unwrap().unwrap().odds_history.points, "どの賭式も同じ時点");
        h.lines.into_iter().map(|l| (l.cars, l.low, l.high)).collect::<Vec<_>>()
    };
    let one = vec![Some(9.9), Some(8.8), Some(7.7)];
    let none = vec![None; 3];
    assert_eq!(read(BetType::Exacta), [(vec![1, 2], one.clone(), one), (vec![1, 3], none.clone(), none)]);
    let (low, high) = (vec![Some(1.5), Some(1.4), Some(1.3)], vec![Some(2.5), Some(2.4), Some(2.3)]);
    assert_eq!(read(BetType::Wide), [(vec![1, 2], low, high)]);
    assert_eq!(read(BetType::Trio), []);
}

#[test]
fn without_a_closing_time_the_next_day_counts_as_closed() {
    let mut s = store();
    let race = key(3, 26, 2);
    for (d, h, win) in [(26, 23, "2.0"), (27, 0, "3.0"), (28, 0, "4.0")] {
        s.ingest(&Resource::Odds(race), &json!({"tnsOddsList": {"1": win}}), day(d).at(h, 0, 0, 0)).unwrap();
    }
    let (points, cars) = odds_history(&s, &race);
    assert_eq!(points.iter().map(|p| p.2).collect::<Vec<_>>(), [false, true]);
    assert_eq!(cars, [(1, vec![Some(2.0), Some(4.0)])]);

    let empty = odds_history(&s, &key(3, 26, 1));
    assert_eq!(empty, (vec![], vec![]));
}

#[test]
fn track_conditions_are_those_at_the_start() {
    let mut s = store();
    // 発走時 5(斑)の1着と、過去成績の 1(湿)が2走(4着と事故)
    let tracks = |s: &Store| -> Vec<_> {
        let p = s.player("0004", &RunFilter::default(), Some(50)).unwrap().unwrap();
        assert_eq!(p.by_track.iter().map(|t| t.runs).sum::<i64>(), p.stats.runs, "走の数が合う");
        p.by_track.iter().map(|t| (t.situation, t.runs, t.first, t.top3)).collect()
    };
    assert_eq!(tracks(&s), [(Some(1), 2, 0, 0), (Some(5), 1, 1, 1)]);
    let wet = &s.player("0004", &RunFilter::default(), Some(50)).unwrap().unwrap().by_track[0];
    assert_eq!((wet.avg_trial_ms, wet.avg_st_ms), (Some(3420.0), Some(250.0)));

    // 発走時の内容がまだないとき、0 は「良」と数えず、発表時の値でも補わない
    let race = key(3, 26, 1);
    let mut info = fixtures::info(&race);
    info["raceSituationCode"] = json!(0);
    s.ingest(&Resource::Info(race), &info, later()).unwrap();
    assert_eq!(tracks(&s), [(Some(0), 1, 1, 1), (Some(1), 2, 0, 0)]);
    assert_eq!(s.race(&race).unwrap().unwrap().at_start.situation, Some(0));
    info["raceSituationCode"] = Value::Null;
    s.ingest(&Resource::Info(race), &info, later()).unwrap();
    assert_eq!(tracks(&s), [(Some(1), 2, 0, 0), (None, 1, 1, 1)], "発表時の 2 で補わない");
    info["raceSituationCode"] = json!(0);
    info["raceWeather"] = Value::Null;
    s.ingest(&Resource::Info(race), &info, later()).unwrap();
    assert_eq!(tracks(&s), [(Some(1), 2, 0, 0), (None, 1, 1, 1)]);
    assert_eq!(s.race(&race).unwrap().unwrap().at_start.situation, None);

    // 出走表の過去成績に同じレースがあれば、そちらの値で分かる
    let next = key(3, 26, 2);
    let mut program = fixtures::program(&next);
    let run = &mut program["latest3List"]["0004"][0];
    run["raceDate"] = json!("2026-12-26");
    run["placeCode"] = json!(3);
    run["raceNo"] = json!(1);
    run["situationCode"] = json!(4);
    // 欠車は走っていないので、走路状態ごとの出走にも数えない
    let absent = &mut program["latest3List"]["0004"][1];
    absent["raceDate"] = json!("2026-10-02");
    absent["accidentName"] = json!("欠責");
    absent["situationCode"] = json!(2);
    s.ingest(&Resource::Program(next), &program, later()).unwrap();
    assert_eq!(tracks(&s), [(Some(1), 2, 0, 0), (Some(4), 1, 1, 1)]);
}

#[test]
fn players_are_found_by_part_of_the_name() {
    let mut s = store();
    let list = json!([{"playerList": [{"playerCode": "0001", "playerName": "架空　一郎", "playerNameKana": "カクウ　イチロウ"}]}]);
    s.ingest(&Resource::Players, &list, later()).unwrap();
    let found = |q: &str| -> Vec<String> {
        let filter = PlayerFilter { query: q.into(), ..Default::default() };
        s.players(&filter, 100).unwrap().players.into_iter().map(|p| p.code).collect()
    };
    assert_eq!(found("").len(), 8);
    // 間の空白は、あってもなくてもよい
    for q in ["架空一郎", "架空 一郎", "空　一", "0001", "かくういち", "ウイチ"] {
        assert_eq!(found(q), ["0001"], "{q}");
    }
    // 記号は、何にでも当たる印ではなく文字として扱う
    assert!(found("%").is_empty() && found("_").is_empty() && found("\\").is_empty());

    let page = s.players(&PlayerFilter { query: "架空".into(), ..Default::default() }, 3).unwrap();
    assert_eq!((page.players.len(), page.total), (3, 8));
}

#[test]
fn players_are_narrowed_by_home_and_rank() {
    let mut s = store();
    let ranked = |s: &mut Store, race: RaceKey, ranks: [Value; 8]| {
        let mut program = fixtures::program(&race);
        for (i, rank) in ranks.into_iter().enumerate() {
            program["playerList"][i]["rank"] = rank;
            program["playerList"][i]["placeCode"] = json!(if i < 3 { 2 } else { 3 });
        }
        s.ingest(&Resource::Program(race), &program, later()).unwrap();
    };
    let none = || Value::Null;
    let r = |rank: &str| json!(rank);
    ranked(&mut s, key(3, 26, 1), ["S-10", "S-9", "A-1", "A-2", "B-1", "S-1", "A-3", "B-2"].map(r));
    // 新しいほうの出走表で、8号車は S に上がった。ランクのない出走表は見ない
    ranked(&mut s, key(3, 26, 2), [none(), none(), none(), none(), none(), none(), none(), r("S-48")]);
    let found = |filter: PlayerFilter| -> Vec<(String, String)> {
        let page = s.players(&filter, 100).unwrap();
        assert_eq!(page.total, page.players.len() as i64);
        page.players.into_iter().map(|p| (p.code, p.rank.unwrap())).collect()
    };
    let pair = |code: &str, rank: &str| (code.to_owned(), rank.to_owned());
    let rank = |rank: &str| PlayerFilter { rank: Some(rank.into()), ..Default::default() };
    let s_class = [pair("0006", "S-1"), pair("0002", "S-9"), pair("0001", "S-10"), pair("0008", "S-48")];
    assert_eq!(found(rank("S")), s_class, "ランクの番号の順");
    assert_eq!(found(PlayerFilter { home_place: Some(2), ..rank("S") }), s_class[1..3]);
    assert_eq!(found(PlayerFilter { query: "架空　二郎".into(), ..rank("S") }), s_class[1..2]);
    let kawaguchi = found(PlayerFilter { home_place: Some(2), ..Default::default() });
    assert_eq!(kawaguchi, [pair("0001", "S-10"), pair("0002", "S-9"), pair("0003", "A-1")], "コードの順");
    assert_eq!(found(rank("")).len(), 8, "画面の空欄は空文字で届く");
    assert_eq!(
        s.player("0008", &RunFilter::default(), None).unwrap().unwrap().player.rank.as_deref(),
        Some("S-48")
    );
}

#[test]
fn favorites_are_kept_even_without_a_name() {
    let s = store();
    s.set_favorite("0002", true, later()).unwrap();
    s.set_favorite("9999", true, later()).unwrap();
    let page = s.players(&PlayerFilter { favorites: true, ..Default::default() }, 100).unwrap();
    let got: Vec<_> = page.players.iter().map(|p| (p.name.as_str(), p.favorite)).collect();
    assert_eq!(got, [("架空　二郎", true), ("9999", true)]);
    assert!(!s.player("0001", &RunFilter::default(), Some(50)).unwrap().unwrap().player.favorite);
}

#[test]
fn a_player_page_mixes_collected_and_past_runs() {
    let mut s = store();
    let profile = Resource::Profile("0004".to_owned());
    s.ingest(&profile, &json!({"profile": {"age": 30}}), later()).unwrap();
    let p = s.player("0004", &RunFilter::default(), Some(50)).unwrap().unwrap();
    // 収集した 12/26 1R の1着と、出走表に付いてきた 12/25(4着)・10/01(事故)
    let runs: Vec<_> = p.history.rows.iter().map(|r| (&r.date[5..], r.finish_order, r.collected)).collect();
    assert_eq!(runs, [("12-26", Some(1), true), ("12-25", Some(4), false), ("10-01", None, false)]);
    assert_eq!((p.history.total, p.stats.runs, p.stats.first, p.stats.accidents), (3, 3, 1, 1));
    let groups = |g: &[store::StatGroup]| g.iter().map(|g| (g.key, g.runs, g.first)).collect::<Vec<_>>();
    assert_eq!(groups(&p.by_place), [(3, 3, 1)]);
    assert_eq!(groups(&p.by_car), [(4, 1, 1)]);
    assert_eq!(p.profile.unwrap().body["profile"]["age"], 30);
    assert_eq!(s.player("0000", &RunFilter::default(), Some(50)).unwrap(), None);
}

#[test]
fn runs_not_collected_as_races_are_found_from_the_newest() {
    let mut s = store();
    let old = RaceKey::new(3, date(2026, 10, 1), 3).unwrap();
    let missing = |s: &Store, filter: RunFilter| {
        let races = s.uncollected("0004", &filter).unwrap();
        assert_eq!(s.player("0004", &filter, Some(1)).unwrap().unwrap().uncollected, races.len());
        races
    };
    let all = RunFilter::default;
    assert_eq!(missing(&s, all()), [key(3, 25, 3), old], "集めた 12/26 の 1R は入らない");
    let from = |day: &str| RunFilter { from: Some(day.to_owned()), ..all() };
    assert_eq!(missing(&s, from("2026-12-01")), [key(3, 25, 3)]);
    assert_eq!(missing(&s, RunFilter { place: Some(2), ..all() }), []);

    // 途中の結果に載っていなければ、まだ集めていない。そろえば、その選手が載っていなくても集め終えた
    let mut body = fixtures::result(&key(3, 25, 3));
    let riders = body["raceResult"].as_array_mut().unwrap();
    riders.retain(|r| r["playerCode"] != json!("0004"));
    let mut partial = body.clone();
    fixtures::make_partial(&mut partial);
    s.ingest(&Resource::Result(key(3, 25, 3)), &partial, day(25).at(16, 0, 0, 0)).unwrap();
    assert_eq!(missing(&s, all()), [key(3, 25, 3), old]);
    // 当日に取ったきりでも、その選手が載っていれば集めてある
    let whole = fixtures::result(&key(3, 25, 3));
    s.ingest(&Resource::Result(key(3, 25, 3)), &whole, day(25).at(17, 0, 0, 0)).unwrap();
    assert_eq!(missing(&s, all()), [old]);
    s.ingest(&Resource::Result(key(3, 25, 3)), &body, later()).unwrap();
    assert_eq!(missing(&s, all()), [old]);
    // 公式サイトにもうないと確かめたら、もう数えない
    s.mark_empty(&Resource::Result(old), later()).unwrap();
    assert_eq!(missing(&s, all()), []);
}

#[test]
fn player_stats_and_history_share_the_same_runs() {
    let mut s = store();
    // 川口の 12/25 は、4番の選手が事故。伊勢崎の 12/24 は欠車
    let (away, absent) = (key(2, 25, 1), key(3, 24, 1));
    for (race, name) in [(away, "落車"), (absent, "欠車")] {
        let mut result = fixtures::result(&race);
        fixtures::add_accident(&mut result, 0);
        result["raceResult"][0]["accidentName"] = json!(name);
        s.ingest(&Resource::Info(race), &fixtures::info(&race), later()).unwrap();
        s.ingest(&Resource::Program(race), &fixtures::program(&race), later()).unwrap();
        s.ingest(&Resource::Result(race), &result, later()).unwrap();
    }
    let read = |f: RunFilter| {
        let p = s.player("0004", &f, Some(50)).unwrap().unwrap();
        let counted = p.history.rows.iter().filter(|r| r.counted).count() as i64;
        assert_eq!(p.stats.runs, counted, "{f:?}");
        assert_eq!(p.by_place.iter().map(|g| g.runs).sum::<i64>(), counted, "{f:?}");
        assert_eq!(p.by_track.iter().map(|g| g.runs).sum::<i64>(), counted, "{f:?}");
        assert_eq!(p.history.total, p.history.rows.len() as i64, "{f:?}");
        p.history.rows.iter().map(|r| (r.place, r.date[5..].to_owned())).collect::<Vec<_>>()
    };
    let run = |place: i64, d: &str| (place, d.to_owned());
    let q = RunFilter::default;
    // 過去成績(12/25 と 10/01)は、伊勢崎と川口の出走表に1組ずつ付いている
    let all = [
        run(3, "12-26"),
        run(3, "12-25"),
        run(2, "12-25"),
        run(2, "12-25"),
        run(3, "12-24"),
        run(3, "10-01"),
        run(2, "10-01"),
    ];
    assert_eq!(read(q()), all);
    assert_eq!(read(RunFilter { from: Some(String::new()), to: Some(String::new()), ..q() }), all);
    let period = RunFilter { from: Some("2026-12-24".into()), to: Some("2026-12-25".into()), ..q() };
    assert_eq!(read(period), all[1..5], "両端の日も入る");
    assert_eq!(
        read(RunFilter { place: Some(2), ..q() }),
        [run(2, "12-25"), run(2, "12-25"), run(2, "10-01")]
    );
    let handicap = s.race(&away).unwrap().unwrap().entries[3].handicap_m;
    let known = [run(3, "12-26"), run(2, "12-25"), run(3, "12-24")];
    assert_eq!(read(RunFilter { handicap, ..q() }), known, "過去成績にはハンデがない");
    assert_eq!(read(RunFilter { handicap: Some(999), ..q() }), []);
    assert_eq!(read(RunFilter { track: Some(5), ..q() }), known);
    assert_eq!(
        read(RunFilter { track: Some(1), ..q() }),
        [run(3, "12-25"), run(2, "12-25"), run(3, "10-01"), run(2, "10-01")]
    );

    let p = s.player("0004", &RunFilter { place: Some(2), ..q() }, Some(50)).unwrap().unwrap();
    assert_eq!(p.handicaps, [handicap.unwrap()], "選択肢は、絞っても減らない");
    let p = s.player("0004", &q(), Some(2)).unwrap().unwrap();
    assert_eq!(
        (p.history.rows.len(), p.history.total, p.stats.runs),
        (2, 7, 6),
        "成績は、出す行の数によらない"
    );
    assert_eq!(s.player("0004", &q(), None).unwrap().unwrap().history.rows.len(), 7);
}

#[test]
fn two_players_are_compared_under_the_same_filter() {
    let mut s = store();
    let q = RunFilter::default;
    let read = |s: &Store, codes: [&str; 2], f: RunFilter| {
        let c = s.compare(codes, &f).unwrap().unwrap();
        for (side, code) in c.sides.iter().zip(codes) {
            let alone = s.player(code, &f, None).unwrap().unwrap();
            assert_eq!(side.player, alone.player);
            assert_eq!(
                (&side.stats, &side.by_track, &side.pace),
                (&alone.stats, &alone.by_track, &alone.pace)
            );
        }
        let met = c.met.iter().map(|[a, b]| {
            assert_eq!((a.place, &a.date, a.race_no), (b.place, &b.date, b.race_no));
            (a.date[5..].to_owned(), a.finish_order, b.finish_order)
        });
        (met.collect::<Vec<_>>(), c.ahead, c.tied)
    };
    let run = |d: &str, a, b| (d.to_owned(), a, b);
    // 12/26 は 0004 が1着で 0005 が2着。12/25 は同じ着で、10/01 は2人とも事故
    let all = vec![run("12-26", Some(1), Some(2)), run("12-25", Some(4), Some(4)), run("10-01", None, None)];
    assert_eq!(read(&s, ["0004", "0005"], q()), (all.clone(), [1, 0], 1), "事故のレースは、先着に数えない");
    let turned = vec![run("12-26", Some(2), Some(1)), all[1].clone(), all[2].clone()];
    assert_eq!(read(&s, ["0005", "0004"], q()), (turned, [0, 1], 1));

    let early = RunFilter { to: Some("2026-12-25".into()), ..q() };
    assert_eq!(read(&s, ["0004", "0005"], early), (all[1..].to_vec(), [0, 0], 1));
    // ハンデは 0002 が 0m、0004 と 0005 が 10m。2人とも条件に合うレースだけを出す
    let ten = || RunFilter { handicap: Some(10), ..q() };
    assert_eq!(read(&s, ["0004", "0005"], ten()), (all[..1].to_vec(), [1, 0], 0));
    for codes in [["0004", "0002"], ["0002", "0004"]] {
        assert_eq!(read(&s, codes, ten()), (vec![], [0, 0], 0), "{codes:?}");
    }
    assert_eq!(s.compare(["0004", "0002"], &ten()).unwrap().unwrap().handicaps, [0, 10], "選択肢は2人分");

    // 片方だけが事故でも、先着に数えない
    let race = key(3, 26, 2);
    let mut result = fixtures::result(&race);
    fixtures::add_accident(&mut result, 0);
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    let (met, ahead, tied) = read(&s, ["0004", "0005"], q());
    assert_eq!((met.len(), &met[0], ahead, tied), (4, &run("12-26", None, Some(2)), [1, 0], 1));
    // 片方が欠車なら、同じレースに乗っていない
    result["raceResult"][0]["accidentName"] = json!("欠車");
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    for codes in [["0004", "0005"], ["0005", "0004"]] {
        assert_eq!(read(&s, codes, q()).0.len(), 3, "{codes:?}");
    }
    // 同じ日の同じ番号のレースでも、場が違えば別のレース
    for (race, other) in [(key(2, 24, 1), "0005"), (key(3, 24, 1), "0004")] {
        let without = |body: Value| serde_json::from_str(&body.to_string().replace(other, "0095")).unwrap();
        s.ingest(&Resource::Program(race), &without(fixtures::program(&race)), later()).unwrap();
        s.ingest(&Resource::Result(race), &without(fixtures::result(&race)), later()).unwrap();
    }
    assert_eq!(s.compare(["0004", "0005"], &q()).unwrap().unwrap().sides.map(|c| c.stats.runs), [6, 5]);
    assert_eq!(read(&s, ["0004", "0005"], q()).0.len(), 3);

    assert_eq!(s.compare(["0004", "0000"], &q()).unwrap(), None);
    assert_eq!(s.compare(["0000", "0004"], &q()).unwrap(), None);
}

#[test]
fn every_run_can_be_listed() {
    let mut s = store();
    let race = key(3, 26, 3);
    let mut program = fixtures::program(&race);
    let run = program["latest3List"]["0004"][0].clone();
    let many = (1..=60).map(|n| {
        let mut run = run.clone();
        run["raceDate"] = json!(day(1).checked_sub(n.days()).unwrap().to_string());
        run
    });
    program["latest3List"]["0004"] = many.collect();
    s.ingest(&Resource::Program(race), &program, later()).unwrap();
    let listed = |rows| {
        let p = s.player("0004", &RunFilter::default(), rows).unwrap().unwrap();
        (p.history.rows.len() as i64, p.history.total, p.stats.runs)
    };
    let (rows, total, runs) = listed(None);
    assert!(rows > 60 && rows == total && rows == runs, "{rows} {total} {runs}");
    assert_eq!(listed(Some(50)), (50, total, runs));
}

#[test]
fn trial_gap_is_averaged_over_runs_that_have_both() {
    let mut s = store();
    let gap = |s: &Store| {
        let p = s.player("0004", &RunFilter::default(), Some(50)).unwrap().unwrap();
        let expected = |track: Option<i64>| {
            let gaps: Vec<_> = (p.history.rows.iter().filter(|r| r.situation == track))
                .filter_map(|r| Some((r.race_ms? - r.trial_ms?) as f64))
                .collect();
            (!gaps.is_empty()).then(|| gaps.iter().sum::<f64>() / gaps.len() as f64)
        };
        for t in &p.by_track {
            assert_eq!(t.avg_gap_ms, expected(t.situation), "{t:?}");
        }
        p.by_track.iter().find(|t| t.situation == Some(5)).unwrap().avg_gap_ms
    };
    let before = gap(&s);
    assert!(before.is_some());
    // 試走タイムのない走が増えても、差の平均は変わらない
    let race = key(3, 24, 1);
    s.ingest(&Resource::Info(race), &fixtures::info(&race), later()).unwrap();
    let mut result = fixtures::result(&race);
    result["raceResult"][0]["raceTime"] = json!("3.900");
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    assert_eq!(gap(&s), before);
}

#[test]
fn pace_is_counted_per_handicap_from_races_with_laps() {
    let mut s = store();
    let pace = |s: &Store, code: &str| {
        let p = s.player(code, &RunFilter::default(), Some(50)).unwrap().unwrap();
        let rows = p.pace.iter();
        rows.map(|r| (r.handicap, r.runs, r.avg_first_rank, r.avg_gain, r.led_laps, r.laps))
            .collect::<Vec<_>>()
    };
    let handicap = |no: usize| s.race(&key(3, 26, 1)).unwrap().unwrap().entries[no - 1].handicap_m;
    let (one, four) = (handicap(1), handicap(4));
    // 架空の結果では、1〜6周目は車番の順、ゴールは 4号車が1着。過去成績の2走には周回がない
    assert_eq!(pace(&s, "0004"), [(four, 1, 4.0, Some(3.0), 0, 6)]);
    let first = pace(&s, "0001");
    assert_eq!((first[0].0, first[0].4, first[0].5), (one, 6, 6), "ゴールは周に数えない");
    assert!(first[0].3.unwrap() < 0.0, "下げた順位は負");

    // 同じハンデの走は、まとめて平均する。1周目だけ8番手だった
    let race = key(3, 23, 1);
    let mut result = fixtures::result(&race);
    for r in result["grandNoteList"][6]["rankList"].as_array_mut().unwrap() {
        if r["carNo"] == "4" {
            r["rank"] = json!(8);
        }
    }
    s.ingest(&Resource::Program(race), &fixtures::program(&race), later()).unwrap();
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    let both = (four, 2, 6.0, Some(5.0), 0, 12);
    assert_eq!(pace(&s, "0004"), [both]);

    // 出走表のないレースは、ハンデが分からないものとして分ける。途中でやめた走は、上げた順位に入れない
    let race = key(3, 24, 1);
    let mut result = fixtures::result(&race);
    fixtures::add_accident(&mut result, 0);
    for lap in result["grandNoteList"].as_array_mut().unwrap() {
        if lap["lapNo"].as_i64().unwrap() > 2 {
            lap["rankList"].as_array_mut().unwrap().retain(|r| r["carNo"] != "4");
        }
    }
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    assert_eq!(pace(&s, "0004"), [both, (None, 1, 4.0, None, 0, 2)]);
}

#[test]
fn search_narrows_by_each_condition() {
    let mut s = store();
    let other = RaceKey::new(2, day(25), 5).unwrap();
    let mut result = fixtures::result(&other);
    fixtures::add_accident(&mut result, 7);
    result["refundInfo"]["rt3"]["list"][0]["refund"] = json!(98760);
    s.ingest(&Resource::Result(other), &result, later()).unwrap();
    let rows = |q: SearchQuery| s.search(&q).unwrap().rows;
    let races = |rows: &[SearchRow]| {
        let mut r: Vec<_> = rows.iter().map(|r| (r.place, r.race_no)).collect();
        r.dedup();
        (r, rows.len())
    };
    let q = SearchQuery::default;

    let all = rows(q());
    assert_eq!(races(&all), (vec![(3, 1), (2, 5)], 16));
    assert_eq!((all[0].finish_order, all[0].title.as_deref()), (Some(1), Some("架空開催")));
    assert_eq!((all[15].finish_order, all[15].accident_name.as_deref()), (None, Some("落車")));
    assert_eq!(races(&rows(SearchQuery { player: Some("架空四郎".into()), ..q() })).1, 2);
    assert_eq!(races(&rows(SearchQuery { place: Some(2), ..q() })).0, [(2, 5)]);
    assert_eq!(races(&rows(SearchQuery { from: Some("2026-12-26".into()), ..q() })).0, [(3, 1)]);
    assert_eq!(races(&rows(SearchQuery { to: Some("2026-12-25".into()), ..q() })).0, [(2, 5)]);
    assert_eq!(rows(SearchQuery { order_min: Some(2), order_max: Some(3), ..q() }).len(), 4);
    assert_eq!(rows(SearchQuery { order_min: Some(8), ..q() }).len(), 1, "事故は8着以下に入れない");
    // 賭式を選ばなければ、どの賭式の払戻でも当たる
    assert_eq!(races(&rows(SearchQuery { min_refund: Some(98760), ..q() })).0, [(2, 5)]);
    let bet = |b: &str| rows(SearchQuery { min_refund: Some(1590), bet_type: Some(b.into()), ..q() });
    assert_eq!(races(&bet("rt3")).0, [(3, 1), (2, 5)]);
    assert!(bet("tns").is_empty());
    // 画面の空欄は空文字で届く
    let blank =
        SearchQuery { player: Some(" ".into()), from: Some(String::new()), to: Some(String::new()), ..q() };
    assert_eq!(rows(blank).len(), 16);
}

#[test]
fn search_finds_accidents_fouls_and_warnings() {
    let mut s = store();
    let race = key(3, 26, 1);
    let mut result = fixtures::result(&race);
    for (index, name) in [(3, "自落"), (4, "他落"), (5, "内突"), (6, "落妨"), (7, "欠責")] {
        fixtures::add_accident(&mut result, index);
        result["raceResult"][index]["accidentName"] = json!(name);
    }
    fixtures::add_warning(&mut result, 4);
    result["raceResult"][0]["foulCode"] = json!("F");
    result["raceResult"][1]["foulCode"] = json!("W");
    result["raceResult"][5]["foulCode"] = json!("F");
    s.ingest(&Resource::Result(race), &result, later()).unwrap();
    let mut program = fixtures::program(&race);
    program["playerList"][4]["trialRetryCode"] = json!(1);
    program["playerList"][0]["trialRetryCode"] = json!(5);
    s.ingest(&Resource::Program(race), &program, later()).unwrap();
    let other = key(2, 25, 5);
    s.ingest(&Resource::Result(other), &fixtures::result(&other), later()).unwrap();

    let cars = |trouble| -> Vec<i64> {
        let q = SearchQuery { trouble: Some(trouble), ..SearchQuery::default() };
        let races = s.search_races(&q).unwrap().rows;
        assert_eq!(races.iter().map(|r| (r.place, r.race_no)).collect::<Vec<_>>(), [(3, 1)], "{trouble:?}");
        s.search(&q).unwrap().rows.iter().map(|r| r.car_no).collect()
    };
    // 着の順は 4、5、7、8、3、6、2、1 号車。着のない車は、車番の順に後ろへ並ぶ
    assert_eq!(cars(Trouble::Fall), [3, 8]);
    assert_eq!(cars(Trouble::Accident), [2, 6]);
    assert_eq!(cars(Trouble::Absent), [1]);
    assert_eq!(cars(Trouble::Flying), [4, 6]);
    assert_eq!(cars(Trouble::StartFoul), [5]);
    assert_eq!(cars(Trouble::Warned), [4]);
    assert_eq!(cars(Trouble::Retrial), [5]);
    let first = &s.search(&SearchQuery { place: Some(3), ..SearchQuery::default() }).unwrap().rows[0];
    assert_eq!((first.foul_code.as_deref(), first.warned, first.retrial), (Some("F"), true, false));
}

#[test]
fn search_can_show_one_line_per_race() {
    let mut s = store();
    let other = key(2, 25, 5);
    let mut result = fixtures::result(&other);
    result["refundInfo"]["rt3"]["list"][0]["refund"] = json!(98760);
    result["refundInfo"]["rf3"]["list"][0]["refund"] = json!(10000);
    s.ingest(&Resource::Result(other), &result, later()).unwrap();
    let q = SearchQuery::default;
    let found = |q: SearchQuery| {
        let page = s.search_races(&q).unwrap();
        assert!(!page.has_more);
        let paid = |r: &RaceLine| {
            let pay = |p: &store::PayoutRow| (p.bet_type.clone(), p.refund_yen.unwrap());
            r.payouts.iter().map(pay).collect::<Vec<_>>()
        };
        page.rows.iter().map(|r| (r.place, r.race_no, paid(r))).collect::<Vec<_>>()
    };
    let pay = |bet: &str, yen: i64| (bet.to_owned(), yen);
    let both = vec![(3, 1, vec![pay("rt3", 1590)]), (2, 5, vec![pay("rt3", 98760)])];
    assert_eq!(found(q()), both, "条件がなければ3連単");
    // 8人とも当てはまっても、1行だけ
    assert_eq!(found(SearchQuery { order_max: Some(8), ..q() }), both);
    assert_eq!(found(SearchQuery { car_no: Some(9), ..q() }), []);
    assert_eq!(found(SearchQuery { place: Some(2), ..q() }), both[1..]);
    // 払戻で探したら、その額に届いた払戻をすべて。賭式の順
    let high = SearchQuery { min_refund: Some(10000), bet_type: Some(String::new()), ..q() };
    assert_eq!(found(high.clone()), [(2, 5, vec![pay("rt3", 98760), pay("rf3", 10000)])]);
    assert_eq!(
        found(SearchQuery { bet_type: Some("rf3".into()), ..high.clone() }),
        [(2, 5, vec![pay("rf3", 10000)])]
    );
    assert_eq!(found(SearchQuery { min_refund: Some(10001), bet_type: Some("rf3".into()), ..q() }), []);
    let win = found(SearchQuery { bet_type: Some("tns".into()), ..q() });
    assert_eq!(win, [(3, 1, vec![pay("tns", 400)]), (2, 5, vec![pay("tns", 400)])]);
    let first = &s.search_races(&q()).unwrap().rows[0];
    assert_eq!(first, &s.day(3, day(26)).unwrap().unwrap().races[0], "1日の表と同じ中身");
}

#[test]
fn search_narrows_by_what_the_race_and_the_notes_say() {
    let mut s = store();
    let other = key(2, 25, 5);
    s.ingest(&Resource::Result(other), &fixtures::result(&other), later()).unwrap();
    let mut info = fixtures::info(&other);
    for (name, value) in [
        ("raceName", json!("８号売店　うまい焼きそば")),
        ("distance", json!(4100)),
        ("nighterName", json!("ミッドナイト")),
        ("periodStartDate", json!("2026-12-25")),
    ] {
        info[name] = value;
    }
    s.ingest(&Resource::Info(other), &info, later()).unwrap();
    s.set_favorite("0004", true, later()).unwrap();
    s.set_memo(&key(3, 26, 1), "メモ", later()).unwrap();
    let q = SearchQuery::default;
    let found = |q: SearchQuery| {
        let rows = s.search(&q).unwrap().rows;
        let mut races: Vec<_> = rows.iter().map(|r| (r.place, r.race_no)).collect();
        races.dedup();
        (races, rows.len())
    };
    assert_eq!(found(SearchQuery { favorites: true, ..q() }), (vec![(3, 1), (2, 5)], 2));
    assert_eq!(found(SearchQuery { memo: true, ..q() }), (vec![(3, 1)], 8));
    assert_eq!(found(SearchQuery { distance: Some(4100), ..q() }), (vec![(2, 5)], 8));
    assert_eq!(found(SearchQuery { distance: Some(3100), ..q() }), (vec![(3, 1)], 8));
    assert_eq!(found(SearchQuery { nighter: Some("ミッドナイト".into()), ..q() }), (vec![(2, 5)], 8));
    assert_eq!(found(SearchQuery { race_name: Some("やきそば".into()), ..q() }).1, 0, "漢字は読まない");
    assert_eq!(found(SearchQuery { race_name: Some("8号 焼きそば".into()), ..q() }), (vec![(2, 5)], 8));
    assert_eq!(
        found(SearchQuery { favorites: true, memo: true, ..q() }),
        (vec![(3, 1)], 1),
        "どちらも満たす"
    );
    let first = &s.race(&key(3, 26, 1)).unwrap().unwrap();
    let handicap = first.entries[3].handicap_m;
    let same = first.entries.iter().filter(|e| e.handicap_m == handicap).count();
    assert_eq!(found(SearchQuery { car_no: Some(4), ..q() }), (vec![(3, 1), (2, 5)], 2));
    // 出走表のない 5R は、ハンデが分からない
    assert_eq!(found(SearchQuery { handicap, ..q() }), (vec![(3, 1)], same));
    assert_eq!(found(SearchQuery { track: first.at_start.situation, ..q() }).1, 16);
    assert_eq!(found(SearchQuery { track: Some(1), ..q() }).1, 0);
    assert_eq!(found(SearchQuery { grade: Some("普通開催".into()), ..q() }).1, 16);
    assert_eq!(found(SearchQuery { grade: Some("G1".into()), ..q() }).1, 0);
    info["raceWeather"] = Value::Null;
    s.ingest(&Resource::Info(other), &info, later()).unwrap();
    let rows = s.search(&SearchQuery { track: first.at_start.situation, ..q() }).unwrap().rows;
    assert_eq!(rows.len(), 8, "発走時の天候がまだのレースは入れない");
    let choices = s.search_choices().unwrap();
    assert_eq!((choices.distances, choices.nighters), (vec![3100, 4100], vec!["ミッドナイト".to_owned()]));
    assert_eq!(
        (choices.grades, choices.handicaps.contains(&handicap.unwrap())),
        (vec!["普通開催".to_owned()], true)
    );
}

/// オッズの数と、欠けている日の一覧
fn odds_of(s: &Store, now: DateTime) -> (i64, Vec<(i64, String)>) {
    let gaps = s.odds_gaps(None, now).unwrap().days;
    (
        s.day(3, day(26)).unwrap().unwrap().day.odds,
        gaps.into_iter().map(|d| (d.place, d.date[5..].to_owned())).collect(),
    )
}

#[test]
fn missing_odds_are_noticed_while_they_can_still_be_fetched() {
    let mut s = store();
    let isesaki = |days: &[&str]| days.iter().map(|d| (3, (*d).to_owned())).collect::<Vec<_>>();
    // ほかの日は、0件だったと確かめておく
    for first in [key(3, 24, 1), key(2, 25, 1), key(3, 25, 1)] {
        s.mark_empty(&Resource::Info(first), date(2027, 1, 4).at(9, 0, 0, 0)).unwrap();
    }
    assert_eq!(odds_of(&s, later()), (0, isesaki(&["12-26"])));

    for no in 1..=10 {
        s.ingest(&Resource::Odds(key(3, 26, no)), &fixtures::odds(), later()).unwrap();
    }
    assert_eq!(odds_of(&s, later()), (10, isesaki(&["12-26"])));
    // 0件でも、1週間は毎日確かめ直すので、まだ欠けている
    s.mark_empty(&Resource::Odds(key(3, 26, 11)), later()).unwrap();
    assert_eq!(odds_of(&s, later()).0, 10);
    // もう出てこないと確かめたら、欠けと数えない
    let gone = date(2027, 1, 5).at(9, 0, 0, 0);
    s.mark_empty(&Resource::Odds(key(3, 26, 11)), gone).unwrap();
    assert_eq!(odds_of(&s, gone), (11, isesaki(&["12-26"])));
    s.ingest(&Resource::Odds(key(3, 26, 12)), &fixtures::odds(), gone).unwrap();
    assert_eq!(odds_of(&s, gone), (12, vec![]));
}

/// 不成立になると、公式サイトからオッズが消える。待っても出てこない
#[test]
fn odds_of_a_race_that_did_not_stand_are_not_waited_for() {
    let mut s = store();
    let (race, other) = (key(3, 26, 3), key(3, 26, 4));
    let mut void = fixtures::result(&race);
    fixtures::make_void(&mut void);
    s.ingest(&Resource::Result(race), &void, later()).unwrap();
    s.ingest(&Resource::Result(other), &fixtures::result(&other), later()).unwrap();
    for race in [race, other] {
        s.mark_empty(&Resource::Odds(race), later()).unwrap();
    }
    assert_eq!(odds_of(&s, later()).0, 1);
    let tomorrow = later().saturating_add(2.days());
    assert!(!s.should_fetch(&Resource::Odds(race), tomorrow).unwrap());
    assert!(s.should_fetch(&Resource::Odds(other), tomorrow).unwrap());
    // 消えるのはオッズだけ
    s.mark_empty(&Resource::Program(race), later()).unwrap();
    assert!(s.should_fetch(&Resource::Program(race), tomorrow).unwrap());
}

#[test]
fn odds_taken_before_the_vote_closed_are_still_missing() {
    let mut s = store();
    let mut body = fixtures::odds();
    let mut fetch = |s: &mut Store, no: i64, h: i8, m: i8| {
        // 取るたびに中身が変わる
        body["tnsOddsList"]["1"] = json!(format!("{h}.{}", m % 10));
        s.ingest(&Resource::Odds(key(3, 26, no)), &body, day(26).at(h, m, 0, 0)).unwrap();
    };
    let count = |s: &Store| odds_of(s, day(27).at(9, 0, 0, 0)).0;
    // 1R の締切は 10:54。2R は時刻が分からない
    fetch(&mut s, 1, 10, 53);
    assert_eq!(count(&s), 0);
    fetch(&mut s, 1, 10, 54);
    assert_eq!(count(&s), 1);
    fetch(&mut s, 2, 23, 59);
    assert_eq!(count(&s), 1);
    s.ingest(&Resource::Odds(key(3, 26, 2)), &fixtures::odds(), day(27).at(0, 30, 0, 0)).unwrap();
    assert_eq!(count(&s), 2);
    // 後から0件と言われ、取れない時期になれば、締切前の値しかなくてもあきらめる
    fetch(&mut s, 3, 9, 0);
    assert_eq!(count(&s), 2);
    s.mark_empty(&Resource::Odds(key(3, 26, 3)), date(2027, 2, 1).at(9, 0, 0, 0)).unwrap();
    assert_eq!(count(&s), 3);
}

#[test]
fn days_with_missing_odds_are_listed_from_the_oldest() {
    let mut s = store();
    // 12/25 の伊勢崎だけは、レースを集めてある
    let k = key(3, 25, 1);
    s.ingest(&Resource::Result(k), &fixtures::result(&k), later()).unwrap();
    let list = |place, now| -> Vec<(i64, String)> {
        let days = s.odds_gaps(place, now).unwrap().days;
        days.into_iter().map(|d| (d.place, d.date[8..].to_owned())).collect()
    };
    let all = [(3, "24"), (2, "25"), (3, "25"), (3, "26")].map(|(p, d)| (p, d.to_owned()));
    assert_eq!(list(None, later()), all, "一覧にあるだけの日も入れる");
    assert_eq!(list(Some(2), later()), all[1..2]);
    // 開催の途中の日は、まだ欠けているとは言えない
    assert_eq!(list(None, day(26).at(18, 0, 0, 0)), all[..3]);
    assert_eq!(list(None, day(27).at(0, 59, 0, 0)), all[..3]);
    assert_eq!(list(None, day(27).at(1, 0, 0, 0)), all);
    // 31 日より前の日は、知らせない
    assert_eq!(list(None, date(2027, 1, 24).at(9, 0, 0, 0)), all);
    assert_eq!(list(None, date(2027, 1, 25).at(9, 0, 0, 0)), all[1..]);
}

#[test]
fn a_day_is_counted_by_what_is_known_about_it() {
    let mut s = store();
    let plan = |s: &Store, days: &[(u8, Date)]| {
        let p = s.collect_plan(days, later()).unwrap();
        (p.days, p.requests, p.unknown)
    };
    // 過去成績だけから見つけた日は、最終レースが分からないので、12 レースとみなす
    assert_eq!(plan(&s, &[(3, date(2026, 10, 1))]), (1, 48, 0));
    assert_eq!(plan(&s, &[(3, date(2026, 10, 2))]), (0, 0, 1));
    // 一覧にあった日でも、1R がないと答えられたら、もう送らない
    assert_eq!(plan(&s, &[(2, day(25))]), (1, 48, 0));
    s.mark_empty(&Resource::Info(key(2, 25, 1)), later()).unwrap();
    assert_eq!(plan(&s, &[(2, day(25))]), (0, 0, 0));
    assert_eq!(plan(&s, &[]), (0, 0, 0));
}

#[test]
fn older_days_are_listed_only_when_asked_for() {
    let mut s = store();
    let run =
        |day: &str| json!({"raceDate": day, "placeCode": 5, "raceNo": 12, "order": "3", "raceTime": "3.500"});
    let mut body = fixtures::program(&key(3, 26, 3));
    body["latest3List"] = json!({"0001": [run("2026-11-28"), run("2026-11-27"), run("2026-10-30"), run("2026-10-29"), run("2025-12-26")]});
    s.ingest(&Resource::Program(key(3, 26, 3)), &body, later()).unwrap();
    // 結果だけがあってオッズのない、11/27 の伊勢崎
    let partial = RaceKey::new(3, date(2026, 11, 27), 1).unwrap();
    s.ingest(&Resource::Info(partial), &fixtures::info(&partial), later()).unwrap();
    s.ingest(&Resource::Program(partial), &fixtures::program(&partial), later()).unwrap();
    let list = |s: &Store, place| {
        let gaps = s.odds_gaps(place, later()).unwrap();
        let days = gaps.days.into_iter().map(|d| (d.place, d.date[2..].to_owned())).collect::<Vec<_>>();
        (gaps.within, days, gaps.older)
    };
    let row = |place: i64, day: &str| (place, day.to_owned());
    let recent = [row(3, "26-12-24"), row(2, "26-12-25"), row(3, "26-12-25"), row(3, "26-12-26")];
    let all: Vec<_> = [
        row(5, "25-12-26"),
        // 伊勢崎の出走表に付いている過去成績
        row(3, "26-10-01"),
        row(5, "26-10-29"),
        row(5, "26-10-30"),
        row(3, "26-11-27"),
        row(5, "26-11-27"),
        row(5, "26-11-28"),
    ]
    .into_iter()
    .chain(recent)
    .collect();
    let results = |s: &Store| -> Vec<String> {
        s.result_gaps(None, later()).unwrap().into_iter().map(|d| d.date[2..].to_owned()).collect()
    };
    // 初めは 31 日前の 11/28 まで
    assert_eq!(list(&s, None), (Some(31), all[6..].to_vec(), 6));
    assert_eq!(results(&s), ["26-11-27"], "オッズの一覧に出ない日は、結果の一覧に出す");
    assert!(s.set_gap_days(Some(60)).unwrap());
    assert_eq!(list(&s, None), (Some(60), all[3..].to_vec(), 3));
    assert_eq!(list(&s, Some(5)), (Some(60), vec![all[3].clone(), all[5].clone(), all[6].clone()], 2));
    assert_eq!(list(&s, Some(2)).2, 0);
    assert_eq!(results(&s), [""; 0], "同じ日を、2つの一覧に並べない");
    assert!(s.set_gap_days(None).unwrap());
    assert_eq!(list(&s, None), (None, all.clone(), 0));
    assert!(!s.set_gap_days(Some(45)).unwrap());
    assert_eq!(s.gap_days().unwrap(), None, "選べない日数では変えない");
    assert_eq!(s.odds_gaps(None, later()).unwrap().choices, [31, 60]);
}

#[test]
fn the_list_of_missing_days_stays_as_it_was_left() {
    let s = store();
    let open = || s.odds_gaps(None, later()).unwrap().open;
    assert!(!open(), "初めは畳んでおく");
    s.set_gaps_open(true).unwrap();
    assert!(open());
    s.set_gaps_open(false).unwrap();
    assert!(!open());
}

#[test]
fn days_with_missing_results_are_listed_until_they_are_complete() {
    let mut s = store();
    let list = |s: &Store, place, now| -> Vec<(i64, String, i64, i64)> {
        let days = s.result_gaps(place, now).unwrap();
        days.into_iter().map(|d| (d.place, d.date[5..].to_owned(), d.results, d.no_result)).collect()
    };
    let row = |day: &str, results, no_result| (3, day.to_owned(), results, no_result);
    // 12/26 は 12 レースのうち 1R だけ。オッズも足りない間は、そちらの一覧にある
    let month_later = date(2027, 1, 27).at(9, 0, 0, 0);
    assert_eq!(list(&s, None, later()), []);
    assert_eq!(s.odds_gaps(None, later()).unwrap().days.len(), 4);
    assert_eq!(list(&s, None, month_later), [row("12-26", 1, 0)], "一覧にあるだけの日は入れない");
    for no in 1..=12 {
        s.ingest(&Resource::Odds(key(3, 26, no)), &fixtures::odds(), later()).unwrap();
    }
    assert_eq!(list(&s, None, later()), [row("12-26", 1, 0)]);
    assert_eq!(list(&s, Some(2), later()), []);
    assert_eq!(list(&s, None, day(27).at(0, 59, 0, 0)), [], "開催の途中の日");

    // 12R だけが途中の結果なら、残る
    let result = |s: &mut Store, no, body: &Value, now| {
        s.ingest(&Resource::Result(key(3, 26, no)), body, now).unwrap();
    };
    let mut partial = fixtures::result(&key(3, 26, 12));
    fixtures::make_partial(&mut partial);
    result(&mut s, 12, &partial, day(26).at(16, 0, 0, 0));
    for no in 2..=10 {
        result(&mut s, no, &fixtures::result(&key(3, 26, no)), later());
    }
    // 11R は、もう出てこないと分かるまで待つ
    s.mark_empty(&Resource::Result(key(3, 26, 11)), later()).unwrap();
    assert_eq!(list(&s, None, later()), [row("12-26", 10, 0)]);
    s.mark_empty(&Resource::Result(key(3, 26, 11)), month_later).unwrap();
    assert_eq!(list(&s, None, month_later), [row("12-26", 10, 1)]);
    result(&mut s, 12, &partial, later());
    assert_eq!(list(&s, None, later()), [], "開催日より後に取ったものは、それで確定");
    let gone = key(3, 26, 11);
    s.ingest(&Resource::Program(gone), &fixtures::program(&gone), later()).unwrap();
    assert_eq!(list(&s, None, later()), [], "もう出てこないと分かった結果は、待たない");
    // 戦績から1レースだけ集めた日は、手を付けていないレースがあっても入れない
    let old = RaceKey::new(3, date(2026, 11, 2), 5).unwrap();
    s.ingest(&Resource::Info(old), &fixtures::info(&old), later()).unwrap();
    assert_eq!(list(&s, None, later()), [], "レース情報だけの日は、まだ集めていない");
    s.ingest(&Resource::Program(old), &fixtures::program(&old), later()).unwrap();
    assert_eq!(list(&s, None, later()), [row("11-02", 0, 0)], "出走表だけで、結果がまだない");
    let again = key(3, 25, 1);
    s.ingest(&Resource::Program(again), &fixtures::program(&again), later()).unwrap();
    assert_eq!(list(&s, None, month_later), [row("12-25", 0, 0), row("11-02", 0, 0)], "新しい日から");
    for race in [old, again] {
        s.ingest(&Resource::Result(race), &fixtures::result(&race), later()).unwrap();
    }
    assert_eq!(list(&s, None, month_later), []);
}

#[test]
fn a_day_lists_every_race_in_one_line() {
    let mut s = store();
    // 2R は1着が同着で、払戻も2通り。3R は上位だけの途中の結果、4R は出走表だけ
    let mut tie = fixtures::result(&key(3, 26, 2));
    tie["raceResult"][1]["order"] = json!(1);
    fixtures::add_accident(&mut tie, 7);
    tie["refundInfo"]["tns"]["list"] =
        json!([{"carNo": 4, "refund": 200, "pop": 3}, {"carNo": 5, "refund": 150, "pop": 1}]);
    tie["refundInfo"]["rt3"]["list"] = json!([
        {"1thCarNo": 4, "2thCarNo": 5, "3thCarNo": 7, "refund": 1590, "pop": 6},
        {"1thCarNo": 5, "2thCarNo": 4, "3thCarNo": 7, "refund": 98760, "pop": 200}]);
    s.ingest(&Resource::Result(key(3, 26, 2)), &tie, later()).unwrap();
    let mut partial = fixtures::result(&key(3, 26, 3));
    fixtures::make_partial(&mut partial);
    s.ingest(&Resource::Result(key(3, 26, 3)), &partial, day(26).at(12, 0, 0, 0)).unwrap();
    s.ingest(&Resource::Info(key(3, 26, 4)), &fixtures::info(&key(3, 26, 4)), later()).unwrap();
    s.set_memo(&key(3, 26, 2), "同着", later()).unwrap();

    let races = s.day(3, day(26)).unwrap().unwrap().races;
    let top =
        |r: &RaceLine| r.top.iter().map(|t| (t.finish_order, t.car_no, t.popularity)).collect::<Vec<_>>();
    let paid = |r: &RaceLine| {
        let pay =
            |p: &store::PayoutRow| (p.bet_type.clone(), p.combo.clone().unwrap(), p.refund_yen.unwrap());
        r.payouts.iter().map(pay).collect::<Vec<_>>()
    };
    let rt3 = |combo: &str, yen: i64| ("rt3".to_owned(), combo.to_owned(), yen);
    assert_eq!(races.iter().map(|r| r.race_no).collect::<Vec<_>>(), [1, 2, 3, 4]);
    let first = &races[0];
    assert_eq!((first.place, first.date.as_str()), (3, "2026-12-26"));
    assert_eq!((first.race_name.as_deref(), first.start_time.as_deref()), (Some("架空特別"), Some("10:56")));
    assert_eq!((first.has_result, first.partial, first.has_memo), (true, false, false));
    assert_eq!(top(first), [(1, 4, Some(3)), (2, 5, None), (3, 7, None)]);
    assert_eq!(
        (first.top[0].player_code.as_str(), first.top[0].player_name.as_str()),
        ("0004", "架空　四郎")
    );
    assert_eq!(paid(first), [rt3("4-5-7", 1590)], "3連単だけ");
    // 着の番号は、応答のまま
    assert_eq!(top(&races[1]), [(1, 4, Some(3)), (1, 5, Some(1)), (3, 7, None)]);
    assert_eq!(paid(&races[1]), [rt3("4-5-7", 1590), rt3("5-4-7", 98760)]);
    assert!(races[1].has_memo);
    assert_eq!((races[2].has_result, races[2].partial, races[2].top.len()), (true, true, 3));
    let coming = &races[3];
    assert_eq!((coming.has_result, coming.partial), (false, false));
    assert_eq!((coming.top.len(), coming.payouts.len()), (0, 0));
}

#[test]
fn days_never_collected_are_found_in_past_runs() {
    let mut s = store();
    let run = |day: &str, place: i64| json!({"raceDate": day, "placeCode": place, "raceNo": 12, "order": "3", "raceTime": "3.500"});
    let mut body = fixtures::program(&key(3, 26, 3));
    body["latest3List"] = json!({
        // 12/24 の伊勢崎は一覧にもある。12/27 は、この出走表より後に分かったことにする
        "0001": [run("2026-12-24", 3), run("2026-12-02", 6), run("2026-12-27", 5)],
        "0002": [run("2026-12-02", 6), run("2026-12-02", 2), run("2026-11-28", 4), run("2026-11-27", 4)],
    });
    s.ingest(&Resource::Program(key(3, 26, 3)), &body, later()).unwrap();
    let list = |s: &Store, place, now| -> Vec<(i64, String, i64)> {
        let days = s.odds_gaps(place, now).unwrap().days;
        days.into_iter().map(|d| (d.place, d.date[5..].to_owned(), d.races)).collect()
    };
    let row = |place: i64, day: &str, races: i64| (place, day.to_owned(), races);
    let all = [
        row(4, "11-28", 0),
        row(2, "12-02", 0),
        row(6, "12-02", 0),
        row(3, "12-24", 0),
        row(2, "12-25", 0),
        row(3, "12-25", 0),
        row(3, "12-26", 3),
        row(5, "12-27", 0),
    ];
    // 31 日前の 11/28 までを知らせる
    assert_eq!(list(&s, None, later()), all);
    assert_eq!(list(&s, Some(2), later()), [all[1].clone(), all[4].clone()]);
    assert_eq!(list(&s, None, day(27).at(20, 0, 0, 0)).last(), Some(&all[6]), "今日はまだ途中");

    // 開催の一覧には足さないが、選べば集められる
    let listed = s.day_months(None).unwrap();
    assert!(listed.iter().flat_map(|m| &m.dates).all(|d| d.as_str() > "2026-12-23"));
    let missed = s.day(6, day(2)).unwrap().unwrap();
    assert_eq!((missed.day.races, missed.races.len()), (0, 0));
    assert_eq!(missed.next.map(|d| (d.place, d.date)), Some((3, "2026-12-24".to_owned())));
    assert_eq!(s.day(6, day(3)).unwrap(), None);
    assert_eq!(s.day(5, day(2)).unwrap(), None, "同じ日の、ほかの場");

    // 0件だった日は、次に確かめる日まで出さない。7日を過ぎて0件なら、もう出さない
    s.mark_empty(&Resource::Info(key(5, 27, 1)), later()).unwrap();
    s.mark_empty(&Resource::Info(key(6, 2, 1)), later()).unwrap();
    let left: Vec<_> = all.iter().filter(|d| d.0 < 5).cloned().collect();
    assert_eq!(list(&s, None, later()), left);
    let next = day(30).at(9, 0, 0, 0);
    assert_eq!(list(&s, None, next).last(), Some(&all[7]));
    assert!(!list(&s, None, next).contains(&all[2]));
    // 1R の情報だけで止まっている日は、まだ集めていない
    s.ingest(&Resource::Info(key(5, 27, 1)), &fixtures::info(&key(5, 27, 1)), next).unwrap();
    assert_eq!(list(&s, None, next).last(), Some(&all[7]));
}

#[test]
fn entries_carry_the_finishes_of_this_meeting() {
    let mut s = store();
    let run = |day: &str, place: i64, race_no: i64, order: &str, accident: Value| json!({"raceDate": day, "placeCode": place, "raceNo": race_no, "order": order, "accidentName": accident, "raceTime": "3.500"});
    let race = key(3, 26, 2);
    let mut body = fixtures::program(&race);
    body["latest5WetTrackList"] = json!({});
    body["latest3List"] = json!({
        // 開催は 12/24 から。その前の日と、ほかの場と、このレースより後は入れない
        "0001": [
            run("2026-12-26", 3, 3, "2", Value::Null), run("2026-12-25", 3, 9, "9", json!("落車")),
            run("2026-12-24", 3, 12, "1", Value::Null), run("2026-12-24", 3, 2, "5", Value::Null),
            run("2026-12-24", 6, 1, "3", Value::Null), run("2026-12-23", 3, 1, "7", Value::Null)],
        "0002": [],
    });
    s.ingest(&Resource::Program(race), &body, later()).unwrap();
    let meeting = |s: &Store, race: &RaceKey, car: i64| {
        let entries = s.race(race).unwrap().unwrap().entries;
        let entry = entries.into_iter().find(|e| e.car_no == car).unwrap();
        let of = |r: store::MeetingRun| (r.date[5..].to_owned(), r.race_no, r.finish_order, r.accident_name);
        entry.meeting.into_iter().map(of).collect::<Vec<_>>()
    };
    let ran = |day: &str, race_no: i64, order: i64| (day.to_owned(), race_no, Some(order), None);
    let fell = ("12-25".to_owned(), 9, None, Some("落車".to_owned()));
    // 12/25 の 3R は、1R の出走表の過去成績から。12/26 の 1R は、集めた結果から
    assert_eq!(
        meeting(&s, &race, 1),
        [ran("12-24", 2, 5), ran("12-24", 12, 1), ran("12-25", 3, 4), fell, ran("12-26", 1, 8)]
    );
    assert_eq!(meeting(&s, &race, 2), [ran("12-25", 3, 4), ran("12-26", 1, 7)]);
    assert_eq!(meeting(&s, &key(3, 26, 1), 2), [ran("12-25", 3, 4)], "自分と後のレースは入れない");

    // 初日なら空。開催の初日が分からないときも空
    let first = key(3, 24, 3);
    s.ingest(&Resource::Program(first), &fixtures::program(&first), later()).unwrap();
    assert_eq!(meeting(&s, &first, 1), [ran("12-24", 2, 5)], "同じ日の前のレース");
    assert_eq!(meeting(&s, &first, 2), []);
    let unknown = key(6, 26, 1);
    s.ingest(&Resource::Program(unknown), &fixtures::program(&unknown), later()).unwrap();
    assert_eq!(meeting(&s, &unknown, 1), []);
}

#[test]
fn a_meeting_lines_up_every_rider_by_day() {
    let mut s = store();
    let view = |s: &Store, d: i8, now: DateTime| {
        let m = s.meeting(3, day(d), now).unwrap().unwrap();
        let days: Vec<_> = m.days.iter().map(|d| (d.day.date[8..].to_owned(), d.races.clone())).collect();
        let riders: Vec<_> = (m.riders.iter())
            .map(|r| {
                let runs = r.runs.iter().map(|r| (r.date[8..].to_owned(), r.race_no, r.finish_order));
                (r.code.clone(), runs.collect::<Vec<_>>())
            })
            .collect();
        (days, riders)
    };
    let (one, two) = ("25".to_owned(), "26".to_owned());
    // 12/25 の 3R は、12/26 の出走表に付いていた過去成績から。並びは 12/26 の 1R の着順
    let (days, riders) = view(&s, 26, later());
    assert_eq!(days, [("24".to_owned(), vec![]), (one.clone(), vec![]), (two.clone(), vec![1])]);
    let order: Vec<_> = riders.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(order, ["0004", "0005", "0007", "0008", "0003", "0006", "0002", "0001"]);
    assert_eq!(riders[0].1, [(one.clone(), 3, Some(4)), (two.clone(), 1, Some(1))]);
    assert_eq!(view(&s, 24, later()), (days, riders), "節のどの日から見ても同じ");
    let m = s.meeting(3, day(26), later()).unwrap().unwrap();
    let entries = s.race(&key(3, 26, 1)).unwrap().unwrap().entries;
    for rider in &m.riders {
        let entry = entries.iter().find(|e| e.player_code == rider.code).unwrap();
        assert_eq!((&rider.rank, &rider.name), (&entry.rank, &entry.player_name));
    }

    // 後の番号のレースが先。着のない人は、その組の終わり。1日に2回走れば、両方出す
    let eleven = key(3, 26, 11);
    let mut result = fixtures::result(&eleven);
    result["raceResult"].as_array_mut().unwrap().truncate(3);
    fixtures::add_accident(&mut result, 0);
    s.ingest(&Resource::Result(eleven), &result, later()).unwrap();
    let (days, riders) = view(&s, 26, later());
    assert_eq!(days[2].1, [1, 11]);
    let order: Vec<_> = riders.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(order, ["0005", "0007", "0004", "0008", "0003", "0006", "0002", "0001"]);
    assert_eq!(riders[2].1[1..], [(two.clone(), 1, Some(1)), (two.clone(), 11, None)]);

    // 前の日までで終えた人は、番号の大きいレースに乗っていても、後ろに並ぶ
    let twelve = key(3, 25, 12);
    let mut result = fixtures::result(&twelve);
    result["raceResult"].as_array_mut().unwrap().truncate(1);
    result["raceResult"][0]["playerCode"] = json!("0099");
    s.ingest(&Resource::Result(twelve), &result, later()).unwrap();
    let (_, riders) = view(&s, 26, later());
    assert_eq!(riders[8], ("0099".to_owned(), vec![(one.clone(), 12, Some(1))]));

    // これからの日は出さない
    assert_eq!(view(&s, 26, morning(24)).0.len(), 2);
    assert_eq!(view(&s, 26, morning(25)).0.len(), 3);
    assert_eq!(s.meeting(6, day(26), later()).unwrap(), None);
    assert!(s.day(3, day(26)).unwrap().unwrap().in_meeting);

    // 期間の中でも、ほかの節の日は入れない。順延で、終わりの日より後になった日は入れる
    let list = |start: &str, days: &[&str]| {
        let days: Vec<Value> = days.iter().map(|d| json!({"raceDate": d, "finalRaceNo": 12})).collect();
        json!([{"placeCode": 3, "periodStartDate": start, "periodEndDate": "2026-12-26", "raceList": days}])
    };
    s.ingest(&Resource::HoldRecent(3), &list("2026-12-25", &["2026-12-25"]), later()).unwrap();
    s.ingest(&Resource::HoldRecent(3), &list("2026-12-24", &["2026-12-27"]), later()).unwrap();
    let (days, riders) = view(&s, 26, later());
    assert_eq!(days.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), ["24", "26", "27"]);
    assert_eq!(riders[0].1, [(two.clone(), 1, Some(2)), (two, 11, Some(2))]);
    assert_eq!(view(&s, 25, later()).0, [(one, vec![12])]);
}

#[test]
fn a_meeting_is_found_from_a_day_never_collected() {
    let mut s = Store::open_in_memory().unwrap();
    let race = key(3, 26, 1);
    s.ingest(&Resource::Program(race), &fixtures::program(&race), later()).unwrap();
    // 出走表だけでは、いつからの節か分からない
    assert_eq!(s.meeting(3, day(25), later()).unwrap(), None);
    assert!(!s.day(3, day(25)).unwrap().unwrap().in_meeting);
    s.ingest(&Resource::Info(race), &fixtures::info(&race), later()).unwrap();
    let missed = s.day(3, day(25)).unwrap().unwrap();
    assert_eq!((missed.day.races, missed.in_meeting), (0, true));
    let m = s.meeting(3, day(25), later()).unwrap().unwrap();
    assert_eq!(m.days.iter().map(|d| &d.day.date[8..]).collect::<Vec<_>>(), ["25", "26"]);
    assert_eq!(m.riders.len(), 8);
    assert!(m.riders.iter().all(|r| r.runs.len() == 1 && r.runs[0].date == "2026-12-25"));
    assert_eq!(s.meeting(3, day(23), later()).unwrap(), None, "期間の外");
}

#[test]
fn entries_carry_the_form_of_that_day() {
    let mut s = store();
    let race = key(3, 26, 1);
    let first = |s: &Store| s.race(&race).unwrap().unwrap().entries.remove(0);
    let form = first(&s).form.unwrap();
    assert_eq!(
        (form.last10, form.gap_ms, form.other_races.as_slice()),
        (Some([1, 1, 0, 8]), Some(98), &[8][..])
    );
    assert_eq!(form.wet.map(|w| (w.rate2, w.hits, w.runs)), Some((0.0, 0, 3)));

    // 後から空の応答が来ても、出走表と一緒に残る
    let blank = json!({"playerList": []});
    s.ingest(&Resource::Program(race), &blank, later()).unwrap();
    assert!(first(&s).form.is_some());
    // 取り直して近況が変わったら、新しいほうを出す
    let mut newer = fixtures::program(&race);
    newer["playerList"][0]["raceDev"] = json!("101");
    s.ingest(&Resource::Program(race), &newer, later()).unwrap();
    assert_eq!(first(&s).form.unwrap().gap_ms, Some(101));
    // 近況のない応答でも、出走表は出る
    newer.as_object_mut().unwrap().retain(|k, _| k == "playerList");
    s.ingest(&Resource::Program(race), &newer, later()).unwrap();
    let entry = first(&s);
    assert_eq!((entry.car_no, entry.form.unwrap().st_ms), (1, None));
}

#[test]
fn riders_are_compared_by_the_races_before_this_one() {
    let mut s = store();
    // 12/26 の 2R。1R は同じ日の前のレースで、4-5-7-8-3-6-2-1 の順に着いた
    let race = key(3, 26, 2);
    let run = |day: &str, race_no: i64, order: &str| json!({"raceDate": day, "placeCode": 3, "raceNo": race_no, "order": order, "raceTime": "3.500"});
    let mut body = fixtures::program(&race);
    body["latest5WetTrackList"] = json!({});
    body["latest3List"] = json!({
        // 1R の結果は集めてあるので、過去成績にもあっても1回と数える。3R はこのレースより後
        "0001": [run("2026-12-20", 5, "2"), run("2026-12-21", 5, "1"), run("2026-12-26", 1, "8"), run("2026-12-26", 3, "1")],
        "0002": [run("2026-12-20", 5, "4"), run("2026-12-21", 5, "9"), run("2026-12-26", 3, "2")],
        "0003": [run("2026-12-20", 5, "2"), run("2026-12-20", 6, "1")],
    });
    let mut fresh = Store::open_in_memory().unwrap();
    let one = key(3, 26, 1);
    fresh.ingest(&Resource::Result(one), &fixtures::result(&one), later()).unwrap();
    fresh.ingest(&Resource::Program(race), &body, later()).unwrap();
    let versus = |s: &Store, race: &RaceKey, car: i64, other: i64| {
        let all = s.race(race).unwrap().unwrap().versus;
        all.iter().find(|v| (v.car_no, v.other) == (car, other)).map(|v| (v.ahead, v.behind, v.tied))
    };
    assert_eq!(versus(&fresh, &race, 1, 2), Some((1, 1, 0)), "事故のあった 12/21 は数えない");
    assert_eq!(versus(&fresh, &race, 2, 1), Some((1, 1, 0)), "逆から見ても同じ");
    assert_eq!(versus(&fresh, &race, 1, 3), Some((0, 1, 1)), "同着");
    assert_eq!(versus(&fresh, &race, 4, 1), Some((1, 0, 0)));
    assert_eq!(fresh.race(&race).unwrap().unwrap().versus.len(), 8 * 7);

    // 1R から見ると、1R 自身とその後のレースは入らない
    s.ingest(&Resource::Program(race), &body, later()).unwrap();
    assert_eq!(versus(&s, &one, 1, 2), Some((1, 0, 1)));
}

#[test]
fn memos_are_found_by_every_word() {
    let s = store();
    let not_here = key(6, 1, 9);
    s.set_memo(&key(3, 26, 1), "２着まで Close\nまくり", later()).unwrap();
    s.set_memo(&key(3, 26, 2), "まくり届かず", later()).unwrap();
    s.set_memo(&not_here, "別の PC で書いた", later()).unwrap();
    s.set_player_memo("0001", "マクリが得意", later()).unwrap();
    s.set_player_memo("9999", "100%_", later()).unwrap();
    let found = |words: &str| {
        let page = s.memos(words).unwrap();
        let races: Vec<_> = page.races.iter().map(|m| (m.place, m.race_no)).collect();
        let players: Vec<_> = page.players.iter().map(|m| m.code.clone()).collect();
        (races, players)
    };
    let all = (vec![(3, 2), (3, 1), (6, 9)], vec!["0001".to_owned(), "9999".to_owned()]);
    assert_eq!(found(" \u{3000}"), all, "言葉がなければ全部。新しいレースから");
    assert_eq!(found("まくり"), (vec![(3, 2), (3, 1)], vec!["0001".to_owned()]), "かなとカナ");
    assert_eq!(found("close\u{3000}2着"), (vec![(3, 1)], vec![]), "幅と大文字小文字、言葉の順");
    assert_eq!(found("まくり 届かない"), (vec![], vec![]));
    assert_eq!(found("%"), (vec![], vec!["9999".to_owned()]), "記号も文字どおりに探す");

    let page = s.memos("").unwrap();
    let collected: Vec<_> = page.races.iter().map(|m| (m.race_name.is_some(), m.collected)).collect();
    assert_eq!(collected, [(false, true), (true, true), (false, false)]);
    assert_eq!((page.players[0].name.is_empty(), page.players[1].name.as_str()), (false, "9999"));

    let marks: Vec<_> = s.day(3, day(26)).unwrap().unwrap().races.iter().map(|r| r.has_memo).collect();
    assert_eq!(marks, [true, true]);
    s.set_memo(&key(3, 26, 2), " ", later()).unwrap();
    s.set_player_memo("0001", "", later()).unwrap();
    assert_eq!(found("まくり"), (vec![(3, 1)], vec![]), "消したメモは出ない");
    assert_eq!(s.player("0001", &RunFilter::default(), Some(50)).unwrap().unwrap().memo, None);
}
