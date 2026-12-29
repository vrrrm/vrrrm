import { useEffect, useState } from "react";
import { api, type Overview } from "./api";

export default function App() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.overview().then(setOverview, (e) => setError(String(e)));
  }, []);

  return (
    <main>
      <h1>Autorace Next(仮)</h1>
      {error && <p role="alert">データを開けませんでした。{error}</p>}
      {overview && (
        <dl>
          <dt>収集したレース</dt>
          <dd>{overview.races.toLocaleString()}</dd>
          <dt>選手</dt>
          <dd>{overview.players.toLocaleString()}</dd>
          <dt>保存した応答</dt>
          <dd>{overview.rawResponses.toLocaleString()}</dd>
          <dt>データベースの版</dt>
          <dd>{overview.schemaVersion}</dd>
        </dl>
      )}
    </main>
  );
}
