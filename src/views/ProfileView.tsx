import type { ReactNode } from "react";
import { meetingName, tightName } from "../format";
import { pick, pickList, pickText } from "../pick";

type Column = readonly [label: string, path: string, show?: string | ((value: string) => string)];

/** 公式のプロフィール。応答の形が変わっても、読めた項目だけを出す */
export default function ProfileView({ body }: { body: unknown }) {
  const names = (path: string) =>
    pickList(body, path)
      .filter((v) => typeof v === "string" && v !== "")
      .join("、");
  return (
    <>
      <Facts
        title="基本情報"
        body={body}
        columns={[
          ["ローマ字", "profile.playerNameEn"],
          ["フリガナ", "profile.playerNameKana"],
          ["所属", "profile.placeName"],
          ["出身地", "profile.hometown"],
          ["年齢", "profile.age", "歳"],
          ["生年月日", "profile.birthday"],
          ["期別", "profile.graduation"],
          ["選手登録", "profile.registDate"],
          ["登録番号", "profile.registNo"],
          ["身長", "profile.height", "cm"],
          ["体重", "profile.weight", "kg"],
          ["血液型", "profile.blood"],
          ["星座", "profile.constellation"],
        ]}
        extra={[
          ["所有車", names("profile.motorcycleList")],
          ["趣味", names("profile.hobbyList")],
        ]}
      />
      <Facts
        title="ランク"
        body={body}
        columns={[
          ["現行ランク", "profile.currentRank"],
          ["前期ランク", "profile.lastRank"],
          ["審査ポイント", "profile.point"],
        ]}
      />
      <Facts
        title="通算成績"
        body={body}
        columns={[
          ["優勝", "totalResult.winCount", "回"],
          ["1着", "totalResult.countOf1th"],
          ["2着", "totalResult.countOf2th"],
          ["3着", "totalResult.countOf3th"],
          ["1着率", "totalResult.rate1", "%"],
          ["2連対率", "totalResult.rate2", "%"],
          ["3連対率", "totalResult.rate3", "%"],
          ["今年の優勝", "thisYearResult.winCount", "回"],
          ["今年の優出", "thisYearResult.advanceFinalCount", "回"],
        ]}
      />
      <Facts
        title="特徴"
        body={body}
        columns={[
          ["S力", "characteristics.startPower"],
          ["独走力", "characteristics.runAlonePower"],
          ["追込み力", "characteristics.catchUpPower"],
          ["雨巧拙", "characteristics.wetTrackSkill"],
          ["コース", "characteristics.course"],
        ]}
      />
      <Facts
        title="近10走"
        body={body}
        columns={[
          ["1着", "latest10Result.countOf1th"],
          ["2着", "latest10Result.countOf2th"],
          ["3着", "latest10Result.countOf3th"],
          ["着外", "latest10Result.countOfOther"],
          ["2連対率", "latest10Result.rate2", "%"],
          ["3連対率", "latest10Result.rate3", "%"],
          ["良走路の平均試走", "latest10GoodTrackResult.traialAveTime"],
          ["良走路の平均競走", "latest10GoodTrackResult.raceAveTime"],
          ["良走路の最高競走", "latest10GoodTrackResult.raceBestTime"],
        ]}
      />
      <Facts
        title="近90日"
        body={body}
        columns={[
          ["出走", "latest90Result.runCount"],
          ["優出", "latest90Result.advanceFinalCount"],
          ["優勝", "latest90Result.winCount"],
          ["直近の優勝", "latest90Result.latestWinDate"],
          ["優勝した場", "latest90Result.latestWinPlace", tightName],
        ]}
      />
      <Rows
        title="近90日の平均"
        rows={[
          ["良", pick(body, "latest90Result.goodTrackTime")],
          ["湿", pick(body, "latest90Result.wetTrackTime")],
        ]}
        columns={[
          ["試走", "traialAveTime"],
          ["競走", "raceAveTime"],
          ["ST", "stAve"],
        ]}
      />
      <Rows
        title="180日の勝率"
        rows={[
          ["良", pick(body, "latest180Result.goodTrack")],
          ["湿", pick(body, "latest180Result.wetTrack")],
        ]}
        columns={[
          ["1着率", "rate1.winRate", "%"],
          ["1着", "rate1.winRatio"],
          ["2連対率", "rate2.winRate", "%"],
          ["2連対", "rate2.winRatio"],
          ["3連対率", "rate3.winRate", "%"],
          ["3連対", "rate3.winRatio"],
        ]}
      />
      <Rows
        title="直近の成績"
        rows={pickList(body, "latest5ResultList").map((r) => [pickText(r, "raceDate") ?? "", r])}
        columns={[
          ["グレード", "gradeName"],
          ["場", "placeName", tightName],
          ["R", "raceNo", "R"],
          ["種別", "raceType"],
          ["着", "order"],
          ["試走", "traialTime"],
          ["競走", "raceTime"],
          ["ST", "st"],
        ]}
      />
      <Titles body={body} />
      <Rows
        title="今後の出場予定"
        rows={pickList(body, "attendScheduleList").map((s) => [
          `${pickText(s, "startDate") ?? ""}〜${pickText(s, "endDate") ?? ""}`,
          s,
        ])}
        columns={[
          ["グレード", "gradeName"],
          ["場", "placeName", tightName],
          ["開催", "title", meetingName],
          ["状況", "status"],
        ]}
      />
    </>
  );
}

/** `show` は、後ろに付ける単位か、読みやすくする関数 */
const cell = (value: string | null, show: Column[2] = "") =>
  value === null ? "" : typeof show === "string" ? value + show : show(value);

interface FactsProps {
  title: string;
  body: unknown;
  columns: readonly Column[];
  extra?: [string, string][];
}

function Facts({ title, body, columns, extra = [] }: FactsProps) {
  const facts = [
    ...columns.map(([label, path, show]) => [label, cell(pickText(body, path), show)] as const),
    ...extra,
  ].filter(([, value]) => value !== "");
  if (facts.length === 0) return null;
  return (
    <>
      <h4>{title}</h4>
      <dl className="facts">
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </>
  );
}

/** 値が1つもない行と、行のない表は出さない */
function Rows({ title, rows, columns }: { title: string; rows: [string, unknown][]; columns: readonly Column[] }) {
  const filled = rows
    .map(([label, row]) => [label, columns.map(([, path, show]) => cell(pickText(row, path), show))] as const)
    .filter(([, cells]) => cells.some((c) => c !== ""));
  if (filled.length === 0) return null;
  return (
    <>
      <h4>{title}</h4>
      <table>
        <thead>
          <tr>
            <th />
            {columns.map(([label]) => (
              <th key={label}>{label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {filled.map(([label, cells], i) => (
            <tr key={i}>
              <th scope="row">{label}</th>
              {cells.map((text, j) => (
                <td key={j}>{text || "-"}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

function Titles({ body }: { body: unknown }): ReactNode {
  const groups = pickList(body, "winTitleList");
  if (groups.length === 0) return null;
  return (
    <>
      <h4>獲得タイトル</h4>
      {groups.map((group, i) => (
        <div key={i}>
          <strong>{pickText(group, "gradeName")}</strong> {cell(pickText(group, "gradeWinCount"), "回")}
          <ul>
            {pickList(group, "titleList").map((title, j) => (
              <li key={j}>
                {pickText(title, "paragraphName")} {pickList(title, "yearList").map(String).join("・")}{" "}
                {cell(pickText(title, "paragraphWinCount"), "回")}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}
