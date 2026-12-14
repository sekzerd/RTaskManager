// Navigation is shared state, so a row menu on any page can open another
// page (Connections -> Details, Processes -> Details) without importing App.

import { signal } from "nsh";

export type PageId =
  | "processes"
  | "performance"
  | "apphistory"
  | "startup"
  | "services"
  | "users"
  | "connections"
  | "details"
  | "settings";

export const page = signal<PageId>("processes");
/** The process the Details page opens on. */
export const detailsPid = signal(0);

export function openDetails(pid: number) {
  detailsPid.set(pid);
  page.set("details");
}
