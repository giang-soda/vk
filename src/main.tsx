import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { type Guarantee, type Settings, DateFormatContext, call } from "./api";
import { ReminderWindow } from "./ReminderWindow";
import { GuaranteeList } from "./GuaranteeList";
import { GuaranteeForm } from "./GuaranteeForm";
import { SettingsPage } from "./SettingsPage";
import { CategoryPage } from "./CategoryPage";
import { HelpPage } from "./HelpPage";
import "./styles.css";

function App() {
  const [page, setPage] = useState<"list" | "deleted" | "categories" | "settings" | "help">("list");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [toast, setToast] = useState<{ s: string; error: boolean; file?: string } | null>(null);
  /** With `file`, the notification also has a button to open its folder. */
  const notify = useCallback((s: string, error = false, file?: string) => setToast({ s, error, file }), []);
  const reload = useCallback(() => call<Settings>("load_settings").then(setSettings, (e) => notify(String(e), true)), [notify]);

  useEffect(() => {
    reload();
  }, [reload]);
  useEffect(() => {
    if (!toast) return;
    const h = setTimeout(() => setToast(null), toast.error || toast.file ? 10000 : 5000);
    return () => clearTimeout(h);
  }, [toast]);

  // Clicking a toast, or the details button in the reminder window, opens that guarantee.
  const [detail, setDetail] = useState<Guarantee | null>(null);
  useEffect(() => {
    const openPending = async () => {
      try {
        const id = await call<number | null>("take_pending_open");
        if (id === null) return;
        const fetchFrom = (deleted: boolean) => call<Guarantee[]>("get_by_ids", { ids: [id], deleted });
        // The form becomes read-only by itself for deleted guarantees.
        const b = (await fetchFrom(false))[0] ?? (await fetchFrom(true))[0];
        if (b) setDetail(b);
        else notify("Thư bảo lãnh trong thông báo này đã bị xóa vĩnh viễn.", true);
      } catch (e) {
        notify(String(e), true);
      }
    };
    const unlisten = listen("open-guarantee", openPending);
    unlisten.then(openPending);
    return () => {
      unlisten.then((f) => f());
    };
  }, [notify]);

  const goTo = (t: typeof page) => {
    if (t === "settings") reload();
    setToast(null);
    setPage(t);
  };

  return (
    <DateFormatContext value={settings?.date_format ?? "dmy"}>
      <header className="app-header">
        <h1>Soda - Sổ theo dõi thư bảo lãnh</h1>
        <nav>
          <button aria-current={page === "list" ? "page" : undefined} onClick={() => goTo("list")}>Danh sách</button>
          <button aria-current={page === "deleted" ? "page" : undefined} onClick={() => goTo("deleted")}>
            <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden>
              <path d="M1.5 3.5h11M5 3.5V2h4v1.5M3 3.5l.6 8.5h6.8L11 3.5M5.7 6v3.5M8.3 6v3.5" />
            </svg>
            Đã xóa
          </button>
          <button aria-current={page === "categories" ? "page" : undefined} onClick={() => goTo("categories")}>Danh mục</button>
          <button aria-current={page === "settings" ? "page" : undefined} onClick={() => goTo("settings")}>Cấu hình</button>
          <button aria-current={page === "help" ? "page" : undefined} onClick={() => goTo("help")}>Trợ giúp</button>
        </nav>
      </header>
      {page === "deleted" && <GuaranteeList key="deleted" isDeleted settings={settings} notify={notify} />}
      {page === "list" && <GuaranteeList key="list" settings={settings} notify={notify} />}
      {page === "categories" && <CategoryPage notify={notify} />}
      {page === "help" && <HelpPage />}
      {page === "settings" && settings && <SettingsPage settings={settings} onSaved={reload} notify={notify} />}
      {detail && (
        <GuaranteeForm key={detail.id} initial={detail} defaultRecipients={settings?.recipients ?? []} notify={notify} onClose={() => setDetail(null)} />
      )}
      {toast && (
        <div className={toast.error ? "toast red" : "toast"} role={toast.error ? "alert" : "status"}>
          <span>{toast.s}</span>
          {toast.file && (
            <button className="toast-action" onClick={() => call("open_folder", { path: toast.file }).then(() => setToast(null), (e) => notify(String(e), true))}>
              Mở thư mục
            </button>
          )}
          <button aria-label="Đóng thông báo" onClick={() => setToast(null)}>×</button>
        </div>
      )}
    </DateFormatContext>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>{getCurrentWindow().label === "reminder" ? <ReminderWindow /> : <App />}</StrictMode>,
);
