import { listen } from "@tauri-apps/api/event";
import { Activity, useCallback, useEffect, useMemo } from "react";
import About from "./About";
import { AlertsProvider } from "./alerts";
import type { PlayerRef, RaceRef } from "./api";
import { ErrorText } from "./components";
import { LinksContext, SharedProvider, useShared, useTrail } from "./hooks";
import { TextSizeSetting, useTextSize } from "./text";
import type { Tab } from "./trail";
import { AppVersion, UpdateBanner, useUpdates } from "./update";
import Collect, { STATES } from "./views/Collect";
import { BackupReminder, Restored } from "./views/DataBackup";
import Players from "./views/Players";
import Races from "./views/Races";
import Search from "./views/Search";
import Settings from "./views/Settings";
import Today from "./views/Today";

const TABS: readonly (readonly [Tab, string])[] = [
  ["today", "本日の開催"],
  ["races", "開催・レース"],
  ["players", "選手"],
  ["search", "検索"],
  ["collect", "データ収集"],
  ["settings", "設定"],
];

export default function App() {
  const { view, open, turn, canBack, canForward } = useTrail();
  const { tab, race, player } = view;
  const updates = useUpdates();
  const textSize = useTextSize();

  const openRace = useCallback((next: RaceRef) => open({ tab: "races", race: next }), [open]);
  const choosePlayer = useCallback((next: PlayerRef) => open({ tab: "players", player: next }), [open]);
  const openPlayer = useCallback((code: string, rival?: string) => choosePlayer({ code, rival }), [choosePlayer]);
  // 締切前の通知を押したとき
  useEffect(() => {
    const listening = listen<RaceRef>("open-race", (e) => openRace(e.payload));
    return () => void listening.then((stop) => stop());
  }, [openRace]);
  const openDays = useCallback(() => open({ tab: "races" }), [open]);
  const openCollect = useCallback(() => open({ tab: "collect" }), [open]);
  const links = useMemo(
    () => ({ openRace, openPlayer, openDays, openCollect }),
    [openRace, openPlayer, openDays, openCollect],
  );

  const views: Record<Tab, React.ReactNode> = {
    today: <Today />,
    races: <Races race={race} onSelect={openRace} />,
    players: <Players player={player} onSelect={choosePlayer} />,
    search: <Search />,
    collect: <Collect />,
    settings: <Settings textSize={<TextSizeSetting {...textSize} />} version={<AppVersion {...updates} />} />,
  };
  return (
    <SharedProvider>
      <AlertsProvider>
        <LinksContext value={links}>
          <header>
            <h1>vrrrm</h1>
            <div className="turns">
              <button type="button" disabled={!canBack} title="前に見ていた画面に戻ります(Alt+←)" onClick={() => turn(-1)}>
                戻る
              </button>
              <button type="button" disabled={!canForward} title="戻る前の画面に進みます(Alt+→)" onClick={() => turn(1)}>
                進む
              </button>
            </div>
            <nav>
              {TABS.map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  className="tab"
                  aria-current={tab === key ? "page" : undefined}
                  onClick={() => open({ tab: key })}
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
