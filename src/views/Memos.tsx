import { useContext, useState } from "react";
import { api, type MemoPage } from "../api";
import { ErrorText, PlayerLink } from "../components";
import { dayLabel, placeName } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";

/** 書いたメモを言葉で探す */
export default function Memos() {
  const { revision } = useShared();
  const [words, setWords] = useState("");
  const { data, error } = useQuery(words, () => api.memos(words), { revision, keep: true });
  return (
    <section>
      <h2>メモ検索</h2>
      <div className="row">
        <input
          type="search"
          className="words"
          aria-label="メモを探す"
          placeholder="メモに書いた言葉"
          value={words}
          onChange={(e) => setWords(e.target.value)}
        />
        <span className="muted">空白で区切ると、すべての言葉が入ったメモだけを出します。</span>
      </div>
      <ErrorText>{error}</ErrorText>
      {data && <Found {...data} searching={words.trim() !== ""} />}
    </section>
  );
}

function Found({ races, players, searching }: MemoPage & { searching: boolean }) {
  const { openRace } = useContext(LinksContext);
  if (races.length + players.length === 0) {
    return <p>{searching ? "この言葉の入ったメモはありません。" : "メモはまだありません。レースと選手の画面で書けます。"}</p>;
  }
  return (
    <>
      <h3>レースのメモ {races.length.toLocaleString()} 件</h3>
      {races.length > 0 && (
        <table className="race-memos">
          <thead>
            <tr>
              <th>日付</th>
              <th>場</th>
              <th>R</th>
              <th>レース名</th>
              <th>メモ</th>
            </tr>
          </thead>
          <tbody>
            {races.map((m) => (
              <tr key={`${m.place}/${m.date}/${m.raceNo}`}>
                <td>
                  {m.collected ? (
                    <button
                      type="button"
                      className="link"
                      onClick={() => openRace({ place: m.place, date: m.date, raceNo: m.raceNo })}
                    >
                      {dayLabel(m.date, true)}
                    </button>
                  ) : (
                    dayLabel(m.date, true)
                  )}
                </td>
                <td>{placeName(m.place)}</td>
                <td>{m.raceNo}R</td>
                <td className="muted">{m.collected ? m.raceName : "レースは未収集"}</td>
                <td className="memo">{m.memo}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <h3>選手のメモ {players.length.toLocaleString()} 件</h3>
      {players.length > 0 && (
        <table className="player-memos">
          <thead>
            <tr>
              <th>選手</th>
              <th>メモ</th>
            </tr>
          </thead>
          <tbody>
            {players.map((m) => (
              <tr key={m.code}>
                <td>
                  <PlayerLink code={m.code} name={m.name} />
                </td>
                <td className="memo">{m.memo}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}
