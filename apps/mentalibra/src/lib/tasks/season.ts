/** The call that suggests a date before a season. */
import { invoke } from "@tauri-apps/api/core";

/** In the order of the year. */
export const seasons = ["Spring", "Summer", "Autumn", "Winter"] as const;

export type Season = (typeof seasons)[number];

/** The next such day, like 2027-10-01. */
export const suggestSeasonDate = (season: Season, months_before: number) =>
  invoke<string>("suggest_season_date", { choice: { season, months_before } });
