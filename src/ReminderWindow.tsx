import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { type DueReminder, GUARANTEE_TYPE, daysLeftText, addDays, call, formatNumber, todayIso, isoDateTime, longDate, selectedNames, useAutoReload } from "./api";

const inMinutes = (minutes: number) => isoDateTime(new Date(Date.now() + minutes * 60000));
const SNOOZE_OPTIONS: [string, () => string][] = [
  ["10 phút", () => inMinutes(10)],
  ["30 phút", () => inMinutes(30)],
  ["1 giờ", () => inMinutes(60)],
  ["3 giờ", () => inMinutes(180)],
  ["09:00 sáng mai", () => `${addDays(todayIso(), 1)}T09:00`],
];

export function ReminderWindow() {
  const [list, setList] = useState<DueReminder[]>([]);
  const [snoozeIndex, setSnoozeIndex] = useState(1);
  const [error, setError] = useState("");
  const reload = useCallback(() => {
    call<DueReminder[]>("list_visible_reminders").then(setList, (e) => setError(String(e)));
  }, []);
  useAutoReload(reload);

  const markSeen = (ids: number[]) => call("mark_seen", { ids }).catch((e) => setError(String(e)));
  const snooze = (ids: number[]) => call("snooze", { ids, until: SNOOZE_OPTIONS[snoozeIndex][1]() }).catch((e) => setError(String(e)));
  const openDetail = (id: number) => call("open_detail", { id }).catch((e) => setError(String(e)));
  const allIds = list.map((n) => n.id);

  // Guarantees below the window's edge are easily missed, so count them as a hint to scroll.
  const listRef = useRef<HTMLUListElement>(null);
  const [belowCount, setBelowCount] = useState(0);
  const itemsBelow = () => {
    const bottomEdge = listRef.current!.getBoundingClientRect().bottom;
    return [...listRef.current!.children].filter((li) => {
      const o = li.getBoundingClientRect();
      return (o.top + o.bottom) / 2 > bottomEdge;
    });
  };
  const updateBelow = () => setBelowCount(itemsBelow().length);
  useLayoutEffect(() => {
    updateBelow();
    const observer = new ResizeObserver(updateBelow);
    observer.observe(listRef.current!);
    return () => observer.disconnect();
  }, [list]);

  return (
    <div className="reminder-window">
      <header>
        <h1>{list.length > 1 ? <><b>{formatNumber(list.length)}</b> thư bảo lãnh cần chú ý</> : "Thư bảo lãnh cần chú ý"}</h1>
        <label>
          Nhắc lại sau{" "}
          <select value={snoozeIndex} onChange={(e) => setSnoozeIndex(+e.target.value)}>
            {SNOOZE_OPTIONS.map(([t], i) => <option key={t} value={i}>{t}</option>)}
          </select>
        </label>
      </header>
      {error && <p className="error" role="alert">{error}</p>}
      <div className="list-frame">
        <ul ref={listRef} onScroll={updateBelow}>
          {list.map(({ id, days_left, guarantee: b }, i) => (
            <li key={id}>
              <strong className={days_left <= 0 ? "red" : ""}>
                {daysLeftText(days_left)}
                {list.length > 1 && <small>Thư {formatNumber(i + 1)}/{formatNumber(list.length)}</small>}
              </strong>
              <dl>
                {(
                  [
                    ["Ngày hết hạn", longDate(b.expiry_date)],
                    ["Khách hàng", b.customer],
                    ["Dự án", b.project],
                    ["Số HĐ", b.contract_no],
                    ["Số thư bảo lãnh", b.guarantee_no],
                    ["Loại bảo lãnh", selectedNames(b, GUARANTEE_TYPE)],
                    ["Ngân hàng", b.bank],
                    ["Giá trị", b.amount ? formatNumber(b.amount) : ""],
                    ["Gia hạn", b.needs_renewal ? "Có phải gia hạn" : ""],
                    ["Ghi chú", b.note],
                  ] as const
                ).filter(([, v]) => v).map(([t, v]) => <div key={t}><dt>{t}</dt><dd>{v}</dd></div>)}
              </dl>
              <div className="row end">
                {/* The test notification uses a sample guarantee, there is nothing to open. */}
                <button disabled={!b.id} title={b.id ? "" : "Thông báo thử không có thư bảo lãnh để mở"} onClick={() => openDetail(b.id)}>Xem chi tiết</button>
                <button onClick={() => snooze([id])}>Nhắc lại sau</button>
                <button className="primary" onClick={() => markSeen([id])}>Đã xem</button>
              </div>
            </li>
          ))}
        </ul>
        {belowCount > 0 && list.length > 1 && (
          <button className="more-below" onClick={() => itemsBelow()[0]?.scrollIntoView({ behavior: "smooth" })}>
            ↓ Còn {formatNumber(belowCount)} thư ở dưới
          </button>
        )}
      </div>
      <footer>
        <small>Đóng cửa sổ này sẽ nhắc lại sau 30 phút.</small>
        {list.length > 1 && (
          <>
            <button onClick={() => snooze(allIds)}>Nhắc lại tất cả</button>
            <button className="primary" onClick={() => markSeen(allIds)}>Đã xem tất cả</button>
          </>
        )}
      </footer>
    </div>
  );
}
