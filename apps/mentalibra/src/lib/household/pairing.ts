/** Calls of the pairing interactions. */
import { invoke } from "@tauri-apps/api/core";

export type DeviceSummary = {
  device_id: string;
  device_name: string;
  member_name: string;
  is_this_device: boolean;
};

export const showDevices = () => invoke<DeviceSummary[]>("show_devices");
