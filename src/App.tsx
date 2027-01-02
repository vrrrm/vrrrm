import { listen } from "@tauri-apps/api/event";
import { Activity, useCallback, useEffect, useMemo, useState } from "react";
import About from "./About";
import { AlertsProvider } from "./alerts";
import type { RaceRef } from "./api";
import { ErrorText } from "./components";
import { LinksContext, type PlayerRef, SharedProvider, useShared } from "./hooks";
import { AppVersion, UpdateBanner, useUpdates } from "./update";
import Collect, { STATES } from "./views/Collect";
import { BackupReminder, Restored } from "./views/DataBackup";
import Players from "./views/Players";
import Races from "./views/Races";
import Search from "./views/Search";
import Settings from "./views/Settings";
import Today from "./views/Today";

const TABS = [
  ["today", "本日の開催"],
  ["races", "開催・レース"],
  ["players", "選手"],
  ["search", "検索"],
  ["collect", "データ収集"],
  ["settings", "設定"],
] as const;

type Tab = (typeof TABS)[number][0];

export default function App() {
  const [tab, setTab] = useState<Tab>("today");
  const [race, setRace] = useState<RaceRef | null>(null);
  const [player, setPlayer] = useState<PlayerRef | null>(null);
  const updates = useUpdates();

  const openRace = useCallback((next: RaceRef) => {
    setRace(next);
    setTab("races");
  }, []);
  const openPlayer = useCallback((code: string, rival?: string) => {
    setPlayer({ code, rival });
    setTab("players");
  }, []);
  // 締切前の通知を押したとき
  useEffect(() => {
    const listening = listen<RaceRef>("open-race", (e) => openRace(e.payload));
    return () => void listening.then((stop) => stop());
  }, [openRace]);
  const openCollect = useCallback(() => setTab("collect"), []);
  const links = useMemo(() => ({ openRace, openPlayer, openCollect }), [openRace, openPlayer, openCollect]);

  const views: Record<Tab, React.ReactNode> = {
    today: <Today />,
    races: <Races race={race} onSelect={setRace} />,
    players: <Players player={player} onSelect={setPlayer} />,
    search: <Search />,
    collect: <Collect />,
    settings: <Settings version={<AppVersion {...updates} />} />,
  };
  return (
    <SharedProvider>
      <AlertsProvider>
        <LinksContext value={links}>
          <header>
            <h1>vrrrm</h1>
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
            <div className="end">
              <CollectorChip onClick={openCollect} />
              <About version={updates.info?.version} />
            </div>
          </header>
          <Startup />
          <Restored />
          <UpdateBanner {...updates} />
          <BackupReminder />
          {/* 隠すだけにして、選んだレースや検索の条件を残す */}
          {TABS.map(([key]) => (
            <Activity key={key} mode={tab === key ? "visible" : "hidden"}>
              <main>{views[key]}</main>
            </Activity>
          ))}
        </LinksContext>
      </AlertsProvider>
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
