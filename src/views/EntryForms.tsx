import { Car, PlayerLink, SortHead, type SortProps } from "../components";
import type { Entry } from "./entryOrder";
import { CAREER, columnKey, type Group, RECENT } from "./formColumns";
import { SortedTitle } from "./SortedTitle";

interface Props extends SortProps {
  entries: Entry[];
}

/** 出走表に付いてくる近況。出走表を集めてあれば、公式サイトに送らずに出せる */
export default function EntryForms({ entries, ...sort }: Props) {
  if (entries.every((e) => e.form === null)) return null;
  return (
    <>
      <SortedTitle {...sort}>近況</SortedTitle>
      <p className="muted">
        このレースの日の値です。着順は、1着-2着-3着-着外の数です。試走、競走、最高は良走路だけの値で、偏差は平均競走から平均試走を引いたものです。
      </p>
      <FormTable className="form" entries={entries} groups={RECENT} {...sort} />
      <SortedTitle {...sort}>今年と通算の成績</SortedTitle>
      <FormTable className="career" entries={entries} groups={CAREER} {...sort} />
    </>
  );
}

function FormTable({ className, entries, groups, ...sort }: Props & { className: string; groups: readonly Group[] }) {
  return (
    <div className="wide">
      <table className={`grouped ${className}`}>
        <thead>
          <tr>
            <SortHead {...sort} id="車番" rowSpan={2}>
              車
            </SortHead>
            <th rowSpan={2}>選手</th>
            {groups.map(([label, columns]) => (
              <th key={label} colSpan={columns.length} scope="colgroup">
                {label}
              </th>
            ))}
          </tr>
          <tr>
            {groups.flatMap(([group, columns]) =>
              columns.map(({ label, high }, i) => {
                const key = columnKey(group, label);
                return (
                  <SortHead key={key} {...sort} id={key} high={high} className={i === 0 ? "num first" : "num"}>
                    {label}
                  </SortHead>
                );
              }),
            )}
          </tr>
        </thead>
        <tbody>
          {entries.map((e) => (
            <tr key={e.carNo} className={e.absent ? "absent" : undefined}>
              <td>
                <Car no={e.carNo} />
              </td>
              <td>
                <PlayerLink code={e.playerCode} name={e.playerName} />
              </td>
              {groups.flatMap(([group, columns]) =>
                columns.map(({ label, show }, i) => (
                  <td key={columnKey(group, label)} className={i === 0 ? "num first" : "num"}>
                    {(e.form && show(e.form)) || "-"}
                  </td>
                )),
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
