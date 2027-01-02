import { useContext } from "react";
import { api } from "../api";
import { FetchButton } from "../components";
import { PLACES } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";

/** レースをまだ1つも集めていないか。読み終えるまでは偽 */
export function useNothingYet(): boolean {
  const { revision } = useShared();
  return useQuery("overview", api.overview, { revision, keep: true }).data?.races === 0;
}

/** 入れた直後に、何から始めるかを出す */
export function Welcome() {
  const { openDays } = useContext(LinksContext);
  return (
    <article className="card first">
      <h3>はじめに</h3>
      <p>
        まだレースを集めていません。vrrrm は、選んだ日のレースを公式サイトから集めて、あとから見返すアプリです。まず1日分を集めてみてください。
      </p>
      <button type="button" className="primary" onClick={openDays}>
        1日分を集めてみる
      </button>
      <p className="muted">公式サイトに送るのは、ボタンを押したときだけです。開いただけでは何も送りません。</p>
    </article>
  );
}

/** 最初の1日分を集めるまでの手順。開催日を知らなくても始められるように、場の一覧を取るところから */
export function FirstSteps() {
  return (
    <article className="card first">
      <h3>最初の1日分を集める</h3>
      <ol>
        <li>
          場を選びます。その場の最近の開催日を、公式サイトから取ります(1件)。
          <div className="row">
            {PLACES.map(([code, name]) => (
              <FetchButton key={code} jobs={[`hold/recent/${code}`]} onFetch={() => api.fetchRecent(code)}>
                {name}
              </FetchButton>
            ))}
          </div>
        </li>
        <li>左の一覧に開催日が並ぶので、見たい日を押します。</li>
        <li>
          「この日の足りない分を集める」を押します。12レースの日で約50件、2〜3分かかります。集まったレースから順に見られます。
        </li>
      </ol>
      <p className="muted">何日分もまとめて集めるときは、「データ収集」を使います。</p>
    </article>
  );
}
