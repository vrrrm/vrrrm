import { useContext } from "react";
import type { RaceDetail } from "../api";
import { Car, PlayerLink } from "../components";
import { LinksContext } from "../hooks";

/** このレースに乗る選手どうしの、これまでの先着の回数。行の選手から見た数 */
export default function VersusTable({ entries, versus }: Pick<RaceDetail, "entries" | "versus">) {
  const { openPlayer } = useContext(LinksContext);
  if (entries.length === 0) return null;
  const find = (carNo: number, other: number) => versus.find((v) => v.carNo === carNo && v.other === other);
  return (
    <>
      <h4>対戦成績</h4>
      {versus.length === 0 ? (
        <p className="muted">この組み合わせで前に走った記録は、手元のデータにはありません。</p>
      ) : (
        <>
          <p className="muted">
            左の選手が、上の車番の選手に先着した回数と、先着された回数です(先着の多いほうは太字)。このレースより前に、2人とも完走したレースだけを数えています。手元にあるのは、集めた結果と、出走表に付いてくる過去成績だけなので、実際にはもっと対戦していることがあります。回数を押すと、2人を比べられます。
          </p>
          <div className="wide">
            <table className="versus">
              <thead>
                <tr>
                  <th>車</th>
                  <th>選手</th>
                  {entries.map((e) => (
                    <th key={e.carNo} className="num">
                      <Car no={e.carNo} />
                    </th>
                  ))}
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
                    {entries.map((o) => {
                      if (o.carNo === e.carNo) return <td key={o.carNo} className="self" />;
                      const v = find(e.carNo, o.carNo);
                      if (!v) return <td key={o.carNo} className="num muted">-</td>;
                      return (
                        <td key={o.carNo} className={v.ahead > v.behind ? "num better" : "num"}>
                          <button
                            type="button"
                            className="link"
                            title="2人を比べる"
                            onClick={() => openPlayer(e.playerCode, o.playerCode)}
                          >
                            {v.ahead}-{v.behind}
                          </button>
                          {v.tied > 0 && <small className="muted"> 同着{v.tied}</small>}
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </>
  );
}
