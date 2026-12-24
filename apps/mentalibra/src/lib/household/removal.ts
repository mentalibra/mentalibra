/** Which devices may have to go together with one of them. */
import type { DeviceSummary } from "./pairing.ts";

/** Every device that joined through a removed one, directly or not. */
export type Companions = {
  /** Let in as devices of the same person. Usually they go too. */
  own: DeviceSummary[];
  /** All others, the newest first. Usually they stay. */
  others: DeviceSummary[];
};

/** This device never goes, nor does whatever it let in itself. */
export function findCompanions(
  devices: DeviceSummary[],
  target: DeviceSummary,
): Companions {
  const found = new Set([target.device_id]);
  const companions: Companions = { own: [], others: [] };
  // Grows while it is read.
  const inviters = [{ device: target, isOwn: true }];
  for (const inviter of inviters) {
    for (const device of devices) {
      const joinedHere = device.added_by === inviter.device.device_id;
      if (!joinedHere || device.is_this_device || found.has(device.device_id))
        continue;
      found.add(device.device_id);
      const isOwn = inviter.isOwn && device.member_id === target.member_id;
      (isOwn ? companions.own : companions.others).push(device);
      inviters.push({ device, isOwn });
    }
  }
  companions.others.sort(
    (a, b) => b.added_at.unix_millis - a.added_at.unix_millis,
  );
  return companions;
}

/** Every device of the person except this one. */
export const devicesOfPerson = (
  devices: DeviceSummary[],
  target: DeviceSummary,
): DeviceSummary[] =>
  devices.filter(
    (device) => device.member_id === target.member_id && !device.is_this_device,
  );
