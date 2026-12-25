import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createContext, useContext, useEffect } from "react";

export interface Reminder {
  id: number;
  remind_at: string; // YYYY-MM-DDTHH:MM
  mail_status: string;
  mail_error: string | null;
  dialog_status: string;
}

export interface Guarantee {
  id: number;
  contract_no: string;
  customer: string;
  project: string;
  /** Selected values by category key, for example "loai_bao_lanh". */
  categories: Record<string, SelectedValue[]>;
  bank: string;
  guarantee_no: string;
  issue_date: string | null; // YYYY-MM-DD
  amount: number;
  deposit_rate: number; // percent
  expiry_date: string;
  needs_renewal: boolean;
  next_reminder_at: string | null; // YYYY-MM-DDTHH:MM, computed from the reminders
  note: string;
  emails: string[];
  reminders: Reminder[];
  deleted_at: string | null;
}

/** Key of the "Loại bảo lãnh" category, same as in db/category.rs. */
export const GUARANTEE_TYPE = "loai_bao_lanh";

export interface SelectedValue { id: number; name: string }

/** Names of the values selected in a category, joined with "; ". */
export const selectedNames = (b: Guarantee, key: string) => (b.categories[key] ?? []).map((x) => x.name).join("; ");

export interface CategoryValue {
  id: number;
  name: string;
  in_use: number;
  deleted: number;
}

export interface Category {
  key: string;
  name: string;
  multiple: boolean;
  values: CategoryValue[];
}

export interface GuaranteePage {
  rows: Guarantee[];
  page: number;
  total: number;
  total_amount: number;
  total_deposit: number;
  active: number;
  expired: number;
  deleted: number;
}

export interface DueReminder {
  id: number;
  days_left: number;
  guarantee: Guarantee;
}

export interface Settings {
  smtp_host: string;
  smtp_port: number;
  sender_email: string;
  sender_name: string;
  recipients: string[];
  date_format: DateFormat;
  start_with_windows: boolean;
  auto_relaunch: boolean;
  has_password: boolean;
}

export const call = <T,>(command: string, args?: Record<string, unknown>) => invoke<T>(command, args);

/** Calls `reload` now and whenever the data changes or the window regains focus. */
export function useAutoReload(reload: () => void) {
  useEffect(() => {
    reload();
    const unlisten = listen("data-changed", reload);
    window.addEventListener("focus", reload);
    return () => {
      unlisten.then((f) => f());
      window.removeEventListener("focus", reload);
    };
  }, [reload]);
}

// ---------- Dates ----------

export type DateFormat = "dmy" | "mdy" | "ymd";
export const DATE_PATTERNS: Record<DateFormat, string> = { dmy: "ngày/tháng/năm", mdy: "tháng/ngày/năm", ymd: "năm-tháng-ngày" };
export const DateFormatContext = createContext<DateFormat>("dmy");
export const useDateFormat = () => useContext(DateFormatContext);

const pad2 = (n: number) => String(n).padStart(2, "0");
export const isoDate = (d: Date) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
export const isoDateTime = (d: Date) => `${isoDate(d)}T${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
export const todayIso = () => isoDate(new Date());

export function addDays(iso: string, n: number) {
  const [y, m, d] = iso.split("-").map(Number);
  return isoDate(new Date(y, m - 1, d + n));
}

export function formatDate(iso: string | null, k: DateFormat) {
  if (!iso) return "";
  const [y, m, d] = iso.split("-");
  if (k === "ymd") return iso;
  return k === "mdy" ? `${+m}/${+d}/${y}` : `${d}/${m}/${y}`;
}

export function longDate(iso: string) {
  const [y, m, d] = iso.split("-").map(Number);
  return `ngày ${d} tháng ${m} năm ${y}`;
}

/** null if the string is not a valid date. */
export function parseDate(s: string, k: DateFormat): string | null {
  const p = s.trim().match(k === "ymd" ? /^(\d{4})[/\-.](\d{1,2})[/\-.](\d{1,2})$/ : /^(\d{1,2})[/\-.](\d{1,2})[/\-.](\d{4})$/);
  if (!p) return null;
  const [a, b, c] = [+p[1], +p[2], +p[3]];
  const [y, m, d] = k === "ymd" ? [a, b, c] : k === "mdy" ? [c, a, b] : [c, b, a];
  const t = new Date(y, m - 1, d);
  return y >= 1990 && y < 2200 && t.getMonth() === m - 1 && t.getDate() === d ? isoDate(t) : null;
}

export const newReminder = (remind_at: string): Reminder => ({
  id: 0, remind_at, mail_status: "", mail_error: null, dialog_status: "",
});
const remindersBefore = (expiry: string, daysBefore: number[]) => daysBefore.map((n) => newReminder(`${addDays(expiry, -n)}T09:00`));
/** Keep in sync with `default_reminders` in db/reminder.rs. */
const DEFAULT_DAYS = [12, 11, 10];
export const daysBetween = (from: string, to: string) => Math.round((Date.parse(to) - Date.parse(from)) / 864e5);
/** Near-expiry label in the list and form, starting with the first default reminder. */
export function expiryWarning(expiry: string) {
  const n = daysBetween(todayIso(), expiry);
  return n >= 0 && n <= Math.max(...DEFAULT_DAYS) ? (n ? `Còn ${n} ngày` : "Hôm nay") : "";
}
export const defaultReminders = (expiry: string) => remindersBefore(expiry, DEFAULT_DAYS);
/** Defaults of old releases, still used by guarantees saved back then. */
const legacyDefaultReminders = (expiry: string) => remindersBefore(expiry, [3, 1, 0]);

/** If the reminders exactly match a default for the old expiry, returns the same default for the new one, otherwise null. */
export function shiftReminders(reminders: Reminder[], oldExpiry: string, newExpiry: string) {
  const key = (list: Reminder[]) => list.map((n) => n.remind_at).sort().join();
  const preset = [defaultReminders, legacyDefaultReminders].find((f) => key(f(oldExpiry)) === key(reminders));
  return preset ? preset(newExpiry) : null;
}

export const daysLeftText = (n: number) =>
  n === 0 ? "Hết hạn hôm nay" : n > 0 ? `Còn ${n} ngày là hết hạn` : `Đã quá hạn ${-n} ngày`;

// ---------- Numbers ----------

/** Reminder emails cannot be sent while any of these is missing. */
export const isEmailIncomplete = (h: Settings | null) => !!h && (!h.sender_email || !h.has_password || !h.recipients.length);

export const formatNumber = (n: number) => n.toLocaleString("en-US");
export const formatRate = (n: number) =>
  `${n.toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 3 })}%`;
export const depositOf = (b: Pick<Guarantee, "amount" | "deposit_rate">) =>
  Math.round((b.amount * b.deposit_rate) / 100);

export const isEmail = (s: string) => /^[a-z0-9_%+-]+(\.[a-z0-9_%+-]+)*@[a-z0-9-]+(\.[a-z0-9-]+)+$/i.test(s);
