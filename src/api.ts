import { invoke } from "@tauri-apps/api/core";

export interface Overview {
  schemaVersion: number;
  rawResponses: number;
  races: number;
  players: number;
}

export const api = {
  overview: () => invoke<Overview>("overview"),
};
