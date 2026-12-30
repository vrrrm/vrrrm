import { Activity, useCallback, useMemo, useState } from "react";
import type { RaceRef } from "./api";
import { ErrorText } from "./components";
import { LinksContext, SharedProvider, useShared } from "./hooks";
import { AppVersion, UpdateBanner, useUpdates } from "./update";
import Collect, { STATES } from "./views/Collect";
import Players from "./views/Players";
import Races from "./views/Races";
import Search from "./views/Search";
import Today from "./views/Today";

const TABS = [
  ["today", "本日の開催"],
  ["races", "開催・レース"],
  ["players", "選手"],
  ["search", "検索"],
  ["collect", "データ収集"],
] as const;

type Tab = (typeof TABS)[number][0];

export default function App() {
  const [tab, setTab] = useState<Tab>("today");
  const [race, setRace] = useState<RaceRef | null>(null);
  const [player, setPlayer] = useState<string | null>(null);
  const [imports, setImports] = useState(0);
  const updates = useUpdates();

  const openRace = useCallback((next: RaceRef) => {
    setRace(next);
    setTab("races");
  }, []);
  const openPlayer = useCallback((code: string) => {
    setPlayer(code);
    setTab("players");
  }, []);
  const openCollect = useCallback(() => setTab("collect"), []);
  const links = useMemo(() => ({ openRace, openPlayer, openCollect }), [openRace, openPlayer, openCollect]);

  const views: Record<Tab, React.ReactNode> = {
    today: <Today />,
    // 開いたままの空のメモ欄が、取り込んだメモを上書きしないように、取り込んだら開き直す
    races: <Races key={imports} selected={race} />,
    players: <Players selected={player} />,
    search: <Search />,
    collect: (
      <Collect onImported={() => setImports((n) => n + 1)}>
        <AppVersion {...updates} />
      </Collect>
    ),
  };
  return (
    <SharedProvider>
      <LinksContext value={links}>
        <header>
          <h1>Autorace Next(仮)</h1>
          <nav>
            {TABS.map(([key, label]) => (
              <button
                key={key}
                type="button"
                className="tab"
                aria-current={tab === key ? "page" : undefined}
                onClick={() => setTab(key)}
              >
                {label}
              </button>
            ))}
          </nav>
          <CollectorChip onClick={openCollect} />
        </header>
        <Startup />
        <UpdateBanner {...updates} />
        {/* 隠すだけにして、選んだレースや検索の条件を残す */}
        {TABS.map(([key]) => (
          <Activity key={key} mode={tab === key ? "visible" : "hidden"}>
            <main>{views[key]}</main>
          </Activity>
        ))}
      </LinksContext>
    </SharedProvider>
  );
}

/** データを開けなかったときは、どの画面でも理由を出す */
function Startup() {
  const { status, statusError } = useShared();
  return !status && statusError ? (
    <div className="banner">
      <ErrorText>データを開けませんでした。{statusError}</ErrorText>
    </div>
  ) : null;
}

function CollectorChip({ onClick }: { onClick: () => void }) {
  const { status } = useShared();
  if (!status || status.state === "idle") return null;
  return (
    <button type="button" className={`status ${status.state}`} onClick={onClick}>
      {STATES[status.state]}
      {status.queued > 0 && ` 残り ${status.queued.toLocaleString()} 件`}
    </button>
  );
}
