import { open, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  type Guarantee, type Settings, type SelectedValue, type Category, type GuaranteePage, GUARANTEE_TYPE, daysBetween, expiryWarning, call, formatDate, formatNumber, formatRate, todayIso, depositOf, selectedNames, isEmailIncomplete, useDateFormat, useAutoReload,
} from "./api";
import { Modal, Button, DateInput } from "./common";
import { GuaranteeForm, emptyGuarantee } from "./GuaranteeForm";
import { DeleteDialog, RETENTION_DAYS, shortName } from "./DeleteDialog";
import { IconButton } from "./Icon";

/** "choice": values from the category page. */
type ColumnKind = "text" | "date" | "number" | "flag" | "choice";
interface Column {
  k: string;
  name: string;
  kind: ColumnKind;
  width: number;
  get: (b: Guarantee) => string | number | boolean | null;
}
const COLUMNS: Column[] = [
  { k: "contract_no", name: "Số HĐ", kind: "text", width: 170, get: (b) => b.contract_no },
  { k: "customer", name: "Khách hàng", kind: "text", width: 130, get: (b) => b.customer },
  { k: "project", name: "Dự án", kind: "text", width: 130, get: (b) => b.project },
  { k: "guarantee_type", name: "Loại bảo lãnh", kind: "choice", width: 120, get: (b) => selectedNames(b, GUARANTEE_TYPE) },
  { k: "bank", name: "Ngân hàng phát hành", kind: "text", width: 130, get: (b) => b.bank },
  { k: "guarantee_no", name: "Số thư bảo lãnh", kind: "text", width: 140, get: (b) => b.guarantee_no },
  { k: "issue_date", name: "Ngày phát hành", kind: "date", width: 110, get: (b) => b.issue_date },
  { k: "amount", name: "Giá trị", kind: "number", width: 180, get: (b) => b.amount },
  { k: "deposit_rate", name: "Tỷ lệ ký quỹ", kind: "number", width: 90, get: (b) => b.deposit_rate },
  { k: "deposit", name: "Số tiền ký quỹ", kind: "number", width: 180, get: depositOf },
  { k: "expiry_date", name: "Ngày hết hạn", kind: "date", width: 110, get: (b) => b.expiry_date },
  { k: "needs_renewal", name: "Có phải gia hạn không", kind: "flag", width: 100, get: (b) => b.needs_renewal },
  { k: "next_reminder", name: "Ngày nhắc gia hạn", kind: "date", width: 150, get: (b) => b.next_reminder_at },
  { k: "note", name: "Ghi chú", kind: "text", width: 200, get: (b) => b.note },
];

/** Group titles and their columns; the note column stands alone. */
const COLUMN_GROUPS: [string, Column[]][] = [
  ["Thông tin HĐ làm bảo lãnh", COLUMNS.slice(0, 3)],
  ["Thông tin thư bảo lãnh phát hành", COLUMNS.slice(3, 10)],
  ["Thông tin gia hạn", COLUMNS.slice(10, 13)],
];
const DELETED_AT_COLUMN: Column = { k: "deleted_at", name: "Ngày giờ xóa", kind: "date", width: 150, get: (b) => b.deleted_at };
const DEFAULT_PAGE_SIZE = 20;
/** Filter once typing has stopped for this many milliseconds. */
const FILTER_DEBOUNCE_MS = 500;
/** Sequence number of list requests, always increasing even when the UI reloads; the backend drops older ones. */
let requestSeq = Date.now();
/** Width of the actions column, fits 3 icons. */
const ACTIONS_WIDTH = 116;

/** `selected`: category value ids, 0 for none selected. */
interface Filter { text?: string; from?: string; to?: string; selected?: number[] }
const isFiltering = (l: Filter) => !!(l.text || l.from || l.to || l.selected);
interface Sort { k: string; desc: boolean }
type Tab = "active" | "expired" | "deleted";
const TAB_NAMES: Record<Tab, string> = { active: "HĐ còn hạn", expired: "HĐ hết hạn", deleted: "Đã xóa" };

function FilterCell({ c, l, options, onChange }: { c: Column; l: Filter; options: SelectedValue[]; onChange: (l: Filter) => void }) {
  const k = useDateFormat();
  const [anchor, setAnchor] = useState<{ left: number; top: number } | null>(null);
  if (c.kind === "text")
    return <input aria-label={`Lọc ${c.name}`} placeholder="Lọc" value={l.text ?? ""} onChange={(e) => onChange({ text: e.target.value })} />;
  if (c.kind === "choice") return <CategoryFilter name={c.name} l={l} options={options} onChange={onChange} />;
  if (c.kind === "flag")
    return (
      <select aria-label={`Lọc ${c.name}`} value={l.text ?? ""} onChange={(e) => onChange({ text: e.target.value })}>
        <option value="">Tất cả</option>
        <option value="yes">Có</option>
        <option value="no">Không</option>
      </select>
    );
  const display = (s: string) => (c.kind === "date" ? formatDate(s, k) : formatNumber(Number(s)));
  const on = l.from || l.to;
  const numberInput = (side: "from" | "to") => (
    <input
      className="number"
      inputMode="decimal"
      value={l[side] ? (l[side]!.includes(".") ? l[side] : formatNumber(Number(l[side]))) : ""}
      onChange={(e) => onChange({ ...l, [side]: e.target.value.replace(/[^\d.]/g, "").replace(/(\..*)\./g, "$1") })}
    />
  );
  return (
    <>
      <button
        className={on ? "filter-button active" : "filter-button"}
        aria-label={`Lọc ${c.name}`}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setAnchor({ left: Math.min(r.left, window.innerWidth - 250), top: r.bottom + 4 });
        }}
      >
        {on ? `${l.from ? display(l.from) : "…"} – ${l.to ? display(l.to) : "…"}` : "Từ – đến"}
      </button>
      {anchor && (
        <>
          <div className="overlay" onClick={() => setAnchor(null)} />
          <div className="popover" style={anchor} onKeyDown={(e) => (e.key === "Escape" || e.key === "Enter") && setAnchor(null)}>
            {(["from", "to"] as const).map((side) => (
              <label key={side}>
                {side === "from" ? "Từ" : "Đến"}
                {c.kind === "date" ? <DateInput value={l[side] || null} onChange={(d) => onChange({ ...l, [side]: d ?? "" })} /> : numberInput(side)}
              </label>
            ))}
            <div className="row end">
              <button onClick={() => { onChange({}); setAnchor(null); }}>Bỏ lọc</button>
              <button className="primary" onClick={() => setAnchor(null)}>Xong</button>
            </div>
          </div>
        </>
      )}
    </>
  );
}

/** Two table rows that can be hidden like columns; first in the list, with their own background. */
const TOTALS_ROW = "totals_row";
const FILTER_ROW = "filter_row";
const VISIBILITY_ITEMS: [string, string][] = [[TOTALS_ROW, "Tổng giá trị"], [FILTER_ROW, "Bộ lọc"], ...COLUMNS.map((c): [string, string] => [c.k, c.name])];

/** Stores hidden columns rather than visible ones, so columns added later show up. */
const HIDDEN_KEY = "hidden-columns";
/** Releases up to 1.0.3 first stored Vietnamese column keys under "cot-an". */
const LEGACY_HIDDEN_KEY = "cot-an";
const LEGACY_COLUMN_KEYS: Record<string, string> = {
  so_hd: "contract_no", khach_hang: "customer", du_an: "project", loai: "guarantee_type", ngan_hang: "bank",
  so_thu: "guarantee_no", phat_hanh: "issue_date", gia_tri: "amount", ty_le: "deposit_rate", ky_quy: "deposit",
  het_han: "expiry_date", gia_han: "needs_renewal", nhac: "next_reminder", ghi_chu: "note",
  hang_tong: TOTALS_ROW, hang_loc: FILTER_ROW,
};
function loadHiddenColumns(): Set<string> {
  try {
    const saved = localStorage.getItem(HIDDEN_KEY);
    const list: unknown = JSON.parse(saved ?? localStorage.getItem(LEGACY_HIDDEN_KEY) ?? "[]");
    if (!Array.isArray(list)) return new Set();
    const keys = saved === null ? list.map((k) => LEGACY_COLUMN_KEYS[k]) : list;
    return new Set(VISIBILITY_ITEMS.map(([k]) => k).filter((k) => keys.includes(k)));
  } catch {
    return new Set();
  }
}

/** Button opening a check list, with an "all" box to tick or clear everything. */
function CheckList(p: {
  label: string;
  text: string;
  className?: string;
  allLabel: string;
  items: [string, string][];
  /** Items with their own background. */
  highlighted?: string[];
  selected: Set<string>;
  onChange: (selected: Set<string>) => void;
}) {
  const [anchor, setAnchor] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const checkedCount = p.items.filter(([k]) => p.selected.has(k)).length;
  const allChecked = checkedCount === p.items.length;
  const toggle = (k: string, on: boolean) => {
    const s = new Set(p.selected);
    on ? s.add(k) : s.delete(k);
    p.onChange(s);
  };
  return (
    <div
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !anchor) return;
        setAnchor(null);
        buttonRef.current?.focus();
      }}
    >
      <button
        ref={buttonRef}
        className={`popover-button ${p.className ?? ""}`}
        aria-label={`${p.label}: ${p.text}`}
        aria-expanded={!!anchor}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setAnchor({ left: Math.min(r.left, window.innerWidth - 240), top: r.bottom + 4, maxHeight: window.innerHeight - r.bottom - 16 });
        }}
      >
        <span>{p.text}</span>
        <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden><path d="M1 1l4 4 4-4" /></svg>
      </button>
      {anchor && (
        <>
          <div className="overlay" onClick={() => setAnchor(null)} />
          <div className="popover check-list" role="group" aria-label={p.label} style={anchor}>
            <label className="check-all">
              <input
                type="checkbox"
                autoFocus
                checked={allChecked}
                ref={(e) => { if (e) e.indeterminate = checkedCount > 0 && !allChecked; }}
                onChange={() => p.onChange(new Set(allChecked ? [] : p.items.map(([k]) => k)))}
              />
              {p.allLabel}
            </label>
            {p.items.map(([k, name]) => (
              <label key={k} className={p.highlighted?.includes(k) ? "highlighted" : undefined}>
                <input type="checkbox" checked={p.selected.has(k)} onChange={(e) => toggle(k, e.target.checked)} />
                {name}
              </label>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

function ColumnPicker({ hidden, onChange }: { hidden: Set<string>; onChange: (hidden: Set<string>) => void }) {
  return (
    <CheckList
      label="Cột hiển thị"
      text={`Cột hiển thị${hidden.size ? ` (${VISIBILITY_ITEMS.length - hidden.size}/${VISIBILITY_ITEMS.length})` : ""}`}
      allLabel="Tất cả"
      items={VISIBILITY_ITEMS}
      highlighted={[TOTALS_ROW, FILTER_ROW]}
      selected={new Set(VISIBILITY_ITEMS.map(([k]) => k).filter((k) => !hidden.has(k)))}
      onChange={(shown) => onChange(new Set(VISIBILITY_ITEMS.map(([k]) => k).filter((k) => !shown.has(k))))}
    />
  );
}

/** Category filter: everything ticked means no filter, nothing ticked shows no guarantee. */
function CategoryFilter({ name, l, options, onChange }: { name: string; l: Filter; options: SelectedValue[]; onChange: (l: Filter) => void }) {
  const items: [string, string][] = [...options.map((x): [string, string] => [String(x.id), x.name]), ["0", "(Chưa chọn)"]];
  const pickedNames = items.filter(([k]) => l.selected?.includes(Number(k))).map(([, t]) => t);
  return (
    <CheckList
      label={`Lọc ${name}`}
      text={!l.selected ? "Tất cả" : pickedNames.length === 1 ? pickedNames[0] : pickedNames.length ? `Đã chọn ${pickedNames.length}` : "Không chọn"}
      className={l.selected ? "filter-button active" : "filter-button"}
      allLabel="Tất cả"
      items={items}
      selected={new Set(l.selected?.map(String) ?? items.map(([k]) => k))}
      onChange={(s) => onChange(s.size === items.length ? {} : { selected: [...s].map(Number) })}
    />
  );
}

const CheckMark = () => (
  <svg className="check-mark" role="img" aria-label="Có" width="20" height="20" viewBox="0 0 20 20">
    <circle cx="10" cy="10" r="9" />
    <path d="M6 10.4l2.7 2.7L14 7.6" />
  </svg>
);

interface ImportPreview { new_guarantees: Guarantee[]; duplicates: string[]; errors: string[]; new_values: string[] }

/** Shared by the list page and the deleted page (`isDeleted`). */
export function GuaranteeList(p: { isDeleted?: boolean; settings: Settings | null; notify: (s: string, error?: boolean, file?: string) => void }) {
  const k = useDateFormat();
  const [result, setResult] = useState<GuaranteePage | null>(null);
  const [mailErrors, setMailErrors] = useState({ count: 0, reason: null as string | null });
  const [tab, setTab] = useState<Tab>(p.isDeleted ? "deleted" : "active");
  const [filters, setFilters] = useState<Record<string, Filter>>({});
  /** null for the page's default order. */
  const [sort, setSort] = useState<Sort | null>(null);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(DEFAULT_PAGE_SIZE);
  /** Guarantee types in the category, for filtering. */
  const [guaranteeTypes, setGuaranteeTypes] = useState<SelectedValue[]>([]);
  const [hiddenColumns, setHiddenColumns] = useState(loadHiddenColumns);
  const [checkedIds, setCheckedIds] = useState<Set<number>>(new Set());
  const [editing, setEditing] = useState<Guarantee | null>(null);
  const [deleting, setDeleting] = useState<{ ids: number[]; samples: Guarantee[] } | null>(null);
  /** Guarantee being confirmed for duplication. */
  const [copying, setCopying] = useState<Guarantee | null>(null);
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
  const withoutReminders = importPreview?.new_guarantees.filter((b) => !b.reminders.length).length ?? 0;
  const [addDefaults, setAddDefaults] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  /** Task in progress, to disable buttons and show a spinner. */
  const [busy, setBusy] = useState<"" | "import" | "export" | "copy" | "restore">("");
  /** Error shown in the open dialog. */
  const [dialogError, setDialogError] = useState("");

  const error = (e: unknown) => p.notify(String(e), true);
  const run = async (job: Exclude<typeof busy, "">, f: () => Promise<void>, onError: (e: string) => void = error) => {
    setBusy(job);
    setDialogError("");
    try {
      await f();
    } catch (e) {
      onError(String(e));
    }
    setBusy("");
  };

  const q = { tab, filters, sort: sort?.k ?? "", desc: sort?.desc ?? false, page, page_size: pageSize };
  const latestKey = JSON.stringify(q);
  /** Query in use: follows `latestKey` once the user stops typing. */
  const [appliedKey, setAppliedKey] = useState(latestKey);
  /** Query of the result on screen. */
  const [loadedKey, setLoadedKey] = useState("");
  const hasFilter = Object.values(filters).some(isFiltering);
  /** The list on screen has not caught up with the latest filter, sort, page or tab. */
  const isLoading = loadedKey !== latestKey;
  useEffect(() => {
    if (appliedKey === latestKey) return;
    // Only wait when filters change; paging, sorting or clearing all filters loads immediately.
    const filterChanged = JSON.stringify(JSON.parse(appliedKey).filters) !== JSON.stringify(JSON.parse(latestKey).filters);
    const h = setTimeout(() => setAppliedKey(latestKey), filterChanged && hasFilter ? FILTER_DEBOUNCE_MS : 0);
    return () => clearTimeout(h);
  }, [appliedKey, latestKey, hasFilter]);
  const reload = useCallback(() => {
    // Only accept the last call; older ones are aborted by the backend, so ignore their errors too.
    const n = ++requestSeq;
    call<GuaranteePage>("list_guarantees", { q: JSON.parse(appliedKey), seq: n })
      .then((r) => n === requestSeq && setResult(r), (e) => n === requestSeq && error(e))
      .then(() => n === requestSeq && setLoadedKey(appliedKey));
    call<typeof mailErrors>("mail_errors").then(setMailErrors, error);
    call<Category[]>("list_categories", { withCounts: false }).then(
      (list) => setGuaranteeTypes(list.find((d) => d.key === GUARANTEE_TYPE)?.values ?? []),
      error,
    );
  }, [appliedKey]);
  useAutoReload(reload);

  const today = todayIso();
  const isDeleted = tab === "deleted";
  const isColumnVisible = (c: Column) => isDeleted || !hiddenColumns.has(c.k);
  const isRowVisible = (k: string) => isDeleted || !hiddenColumns.has(k);
  const visibleColumns = isDeleted ? [DELETED_AT_COLUMN, ...COLUMNS] : COLUMNS.filter(isColumnVisible);
  const rows = result?.rows ?? [];
  const total = result?.total ?? 0;
  const tabCounts = { active: result?.active ?? 0, expired: result?.expired ?? 0, deleted: result?.deleted ?? 0 };
  const bookTotal = tabCounts.active + tabCounts.expired;
  const clearSelection = () => setCheckedIds(new Set());
  const resetView = () => {
    if (hasFilter) clearSelection();
    setFilters({});
    setSort(null);
    setPageSize(DEFAULT_PAGE_SIZE);
    setPage(1);
  };
  const changeHidden = (hidden: Set<string>) => {
    setHiddenColumns(hidden);
    localStorage.setItem(HIDDEN_KEY, JSON.stringify([...hidden]));
    // Hiding a column also drops its filter and sort, and hiding the filter row drops all filters, so the list is never filtered by an input that is not visible.
    const dropsFilter = (k: string) => hidden.has(FILTER_ROW) || hidden.has(k);
    const hidesActiveFilter = Object.entries(filters).some(([k, l]) => dropsFilter(k) && isFiltering(l));
    if (hidesActiveFilter) {
      setFilters(Object.fromEntries(Object.entries(filters).filter(([k]) => !dropsFilter(k))));
      clearSelection();
    }
    const dropsSort = sort && hidden.has(sort.k);
    if (dropsSort) setSort(null);
    if (hidesActiveFilter || dropsSort) setPage(1);
  };
  const switchTab = (x: Tab) => {
    if (x === tab) return;
    setTab(x);
    setPage(1);
    clearSelection();
    setResult((c) => c && { ...c, rows: [], total: 0, total_amount: 0, total_deposit: 0, page: 1 });
  };
  const defaultSort: Sort = { k: isDeleted ? "deleted_at" : "expiry_date", desc: tab !== "active" };
  const currentSort = sort ?? defaultSort;
  const toggleSort = (c: Column) => {
    // Clicks cycle through ascending, descending, then the default.
    // The default column only toggles between the two directions.
    const next: Sort = { k: c.k, desc: currentSort.k === c.k && !currentSort.desc };
    const backToDefault = currentSort.k === c.k && currentSort.desc && c.k !== defaultSort.k;
    setSort(backToDefault || (next.k === defaultSort.k && next.desc === defaultSort.desc) ? null : next);
    setPage(1);
  };
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const currentPage = result?.page ?? 1;
  const offset = (currentPage - 1) * pageSize;
  const wholePageChecked = rows.length > 0 && rows.every((b) => checkedIds.has(b.id));
  const selectRows = (list: Guarantee[], on: boolean) =>
    setCheckedIds((c) => {
      const s = new Set(c);
      for (const b of list) on ? s.add(b.id) : s.delete(b.id);
      return s;
    });
  const columnTotals: Record<string, number | undefined> = { amount: result?.total_amount, deposit: result?.total_deposit };

  const pickFile = async () => {
    const path = await open({ title: "Chọn file Excel", filters: [{ name: "Excel", extensions: ["xlsx", "xls", "xlsm"] }] }).catch(error);
    if (path)
      run("import", async () => {
        setImportPreview(await call<ImportPreview>("read_excel", { path }));
        setAddDefaults(false);
      });
  };
  const confirmImport = () =>
    run("import", async () => {
      const n = await call<number>("import_excel", { list: importPreview!.new_guarantees, addDefaults });
      setImportPreview(null);
      p.notify(`Đã nhập ${formatNumber(n)} thư bảo lãnh`);
    }, setDialogError);
  const exportFile = async (scope: "all" | "active" | "expired" | "selected") => {
    setExportOpen(false);
    const path = await save({
      title: "Lưu file Excel",
      defaultPath: `So theo doi thu bao lanh ${today}.xlsx`,
      filters: [{ name: "Excel", extensions: ["xlsx"] }],
    }).catch(error);
    if (path)
      run("export", async () => {
        const n = await call<number>("export_excel", { path, scope, ids: scope === "selected" ? [...checkedIds] : [] });
        p.notify(`Đã xuất ${formatNumber(n)} dòng ra ${path}`, false, path);
      });
  };
  const askDelete = (ids: number[]) => {
    call<Guarantee[]>("get_by_ids", { ids: ids.slice(0, 20), deleted: isDeleted }).then((samples) => setDeleting({ ids, samples }), error);
  };
  /** Saves the copy right away, then opens it for editing. */
  const duplicate = () =>
    run("copy", async () => {
      const id = await call<number>("save_guarantee", { b: { ...copying!, id: 0 } });
      const [b] = await call<Guarantee[]>("get_by_ids", { ids: [id], deleted: false });
      setCopying(null);
      setEditing(b);
    }, setDialogError);
  const restore = (ids: number[]) =>
    run("restore", async () => {
      const n = await call<number>("restore", { ids });
      clearSelection();
      p.notify(`Đã khôi phục ${formatNumber(n)} thư bảo lãnh`);
    });

  const renderCell = (c: Column, b: Guarantee) => {
    const v = c.get(b);
    if (c.kind === "date") {
      const [d, time] = ((v as string | null) ?? "").split("T");
      return time ? `${formatDate(d, k)} ${time}` : formatDate(d, k);
    }
    if (c.k === "deposit_rate") return formatRate(v as number);
    if (c.kind === "number") return formatNumber(v as number);
    if (c.kind === "flag") return v ? <CheckMark /> : "";
    // Long notes show 2 lines; hover to read everything.
    if (c.k === "note") return v && <div className="clamp-2" title={v as string}>{v}</div>;
    return v;
  };
  const cellNote = (c: Column, b: Guarantee) => {
    if (c.k === "deleted_at") {
      const n = RETENTION_DAYS - daysBetween(b.deleted_at!.slice(0, 10), today);
      return n > 0 ? `Tự xóa hẳn sau ${n} ngày` : "Tự xóa hẳn hôm nay";
    }
    return c.k === "expiry_date" && !isDeleted ? expiryWarning(b.expiry_date) : "";
  };
  const renderHeader = (c: Column, rowSpan?: number) => {
    const isActive = currentSort.k === c.k;
    return (
      <th key={c.k} rowSpan={rowSpan} aria-sort={isActive ? (currentSort.desc ? "descending" : "ascending") : undefined}>
        <button className={isActive ? "sort-button sorted" : "sort-button"} title={`Sắp xếp theo ${c.name}`} onClick={() => toggleSort(c)}>
          {c.name}
          <svg width="9" height="14" viewBox="0 0 9 14" aria-hidden>
            <path className={isActive && !currentSort.desc ? "on" : ""} d="M4.5 1L8 5.5H1z" />
            <path className={isActive && currentSort.desc ? "on" : ""} d="M4.5 13L1 8.5h7z" />
          </svg>
        </button>
      </th>
    );
  };

  return (
    <main className={isDeleted ? "list-page deleted-page" : "list-page"}>
      {!isEmailIncomplete(p.settings) && !isDeleted && mailErrors.count > 0 && (
        <div className="banner red" role="alert">
          <span>Chưa gửi được email nhắc cho {formatNumber(mailErrors.count)} thư bảo lãnh, ứng dụng sẽ tự gửi lại. {mailErrors.reason}</span>
          <button onClick={() => call("resend_mails").catch(error)}>Gửi lại ngay</button>
        </div>
      )}

      <div className="toolbar">
        {isDeleted ? (
          <h2>Thư bảo lãnh đã xóa <span>{formatNumber(tabCounts.deleted)}</span></h2>
        ) : (
          <div className="tabs" role="tablist">
            {(["active", "expired"] as const).map((x) => (
              <button key={x} role="tab" aria-selected={tab === x} onClick={() => switchTab(x)}>
                {TAB_NAMES[x]} <span>{formatNumber(tabCounts[x])}</span>
              </button>
            ))}
          </div>
        )}
        {!isDeleted && <ColumnPicker hidden={hiddenColumns} onChange={changeHidden} />}
        {(hasFilter || sort || pageSize !== DEFAULT_PAGE_SIZE || currentPage > 1) && (
          <button title={`Bỏ mọi bộ lọc và sắp xếp, về trang 1 và ${DEFAULT_PAGE_SIZE} dòng mỗi trang`} onClick={resetView}>Đặt lại bộ lọc</button>
        )}
        {result && isLoading && <span className="loading-text" role="status"><span className="spinner" aria-hidden />Đang tải danh sách…</span>}
        <span className="spacer" />
        {isDeleted ? (
          <>
            <Button loading={busy === "restore"} disabled={!checkedIds.size || !!busy} onClick={() => restore([...checkedIds])}>
              Khôi phục đã chọn{checkedIds.size > 0 && ` (${formatNumber(checkedIds.size)})`}
            </Button>
            <Button className="red" disabled={!checkedIds.size || !!busy} onClick={() => askDelete([...checkedIds])}>
              Xóa vĩnh viễn{checkedIds.size > 0 && ` (${formatNumber(checkedIds.size)})`}
            </Button>
          </>
        ) : (
          <>
            <Button className="red" disabled={!checkedIds.size || !!busy} onClick={() => askDelete([...checkedIds])}>
              Xóa đã chọn{checkedIds.size > 0 && ` (${formatNumber(checkedIds.size)})`}
            </Button>
            <Button loading={busy === "import"} disabled={!!busy} onClick={pickFile}>{busy === "import" ? "Đang nhập…" : "Nhập Excel"}</Button>
            <Button loading={busy === "export"} disabled={!!busy || !bookTotal} onClick={() => setExportOpen(true)}>{busy === "export" ? "Đang xuất…" : "Xuất Excel"}</Button>
            <button className="primary" onClick={() => setEditing(emptyGuarantee())}>Thêm thư bảo lãnh</button>
          </>
        )}
      </div>

      {isDeleted && (
        <p className="deleted-note">
          Các thư đã xóa không còn được nhắc hạn. Mỗi thư được giữ {RETENTION_DAYS} ngày để khôi phục, sau đó tự xóa vĩnh viễn.
        </p>
      )}

      {checkedIds.size > 0 && (
        <div className="row">
          <span>Đang chọn {formatNumber(checkedIds.size)} hàng.</span>
          {wholePageChecked && !isLoading && checkedIds.size < total && (
            <button className="subtle" onClick={() => call<number[]>("matching_ids", { q }).then((ids) => setCheckedIds(new Set(ids)), error)}>
              Chọn tất cả {formatNumber(total)} hàng{hasFilter ? " khớp bộ lọc" : isDeleted ? "" : " trong tab"}
            </button>
          )}
          <button className="subtle" onClick={clearSelection}>Bỏ chọn</button>
        </div>
      )}

      <div className="table-scroll">
        <table style={{ width: 40 + 50 + ACTIONS_WIDTH + visibleColumns.reduce((s, c) => s + c.width, 0) }}>
          <colgroup>
            <col style={{ width: 40 }} />
            <col style={{ width: 50 }} />
            {visibleColumns.map((c) => <col key={c.k} style={{ width: c.width }} />)}
            <col style={{ width: ACTIONS_WIDTH }} />
          </colgroup>
          <thead>
            <tr>
              <th rowSpan={2}>
                <input
                  type="checkbox"
                  aria-label="Chọn tất cả hàng trong trang"
                  checked={wholePageChecked}
                  ref={(e) => { if (e) e.indeterminate = !wholePageChecked && rows.some((b) => checkedIds.has(b.id)); }}
                  onChange={(e) => selectRows(rows, e.target.checked)}
                />
              </th>
              <th rowSpan={2}>STT</th>
              {isDeleted && renderHeader(DELETED_AT_COLUMN, 2)}
              {COLUMN_GROUPS.map(([name, list]) => {
                const n = list.filter(isColumnVisible).length;
                return n > 0 && <th key={name} colSpan={n}>{name}</th>;
              })}
              {COLUMNS.slice(-1).filter(isColumnVisible).map((c) => renderHeader(c, 2))}
              <th rowSpan={2} className="sticky-col">Thao tác</th>
            </tr>
            <tr>{COLUMN_GROUPS.flatMap(([, list]) => list).filter(isColumnVisible).map((c) => renderHeader(c))}</tr>
            {isRowVisible(FILTER_ROW) && <tr className="filter-row">
              <th />
              <th />
              {visibleColumns.map((c) => (
                <th key={c.k}>
                  <FilterCell c={c} options={guaranteeTypes} l={filters[c.k] ?? {}} onChange={(l) => { setFilters((x) => ({ ...x, [c.k]: l })); setPage(1); clearSelection(); }} />
                </th>
              ))}
              <th className="sticky-col" />
            </tr>}
          </thead>
          <tbody>
            {rows.map((b, i) => (
              <tr key={b.id} className={checkedIds.has(b.id) ? "checked" : ""} onDoubleClick={() => setEditing(b)}>
                <td onDoubleClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" aria-label={`Chọn hàng ${offset + i + 1}`} checked={checkedIds.has(b.id)} onChange={(e) => selectRows([b], e.target.checked)} />
                </td>
                <td>{offset + i + 1}</td>
                {visibleColumns.map((c) => {
                  const noteText = cellNote(c, b);
                  return (
                    <td key={c.k} className={c.k === "note" ? "left" : c.k === "amount" || c.k === "deposit" ? "right" : ""}>
                      {renderCell(c, b)}
                      {noteText && <em>{noteText}</em>}
                    </td>
                  );
                })}
                <td className="sticky-col" onDoubleClick={(e) => e.stopPropagation()}>
                  {isDeleted ? (
                    <>
                      <IconButton icon="view" name="Xem chi tiết" onClick={() => setEditing(b)} />
                      <IconButton icon="restore" name="Khôi phục" disabled={!!busy} onClick={() => restore([b.id])} />
                      <IconButton icon="delete" name="Xóa vĩnh viễn" className="red" disabled={!!busy} onClick={() => setDeleting({ ids: [b.id], samples: [b] })} />
                    </>
                  ) : (
                    <>
                      <IconButton icon="edit" name="Sửa" onClick={() => setEditing(b)} />
                      <IconButton icon="copy" name="Tạo bản sao" disabled={!!busy} onClick={() => { setDialogError(""); setCopying(b); }} />
                      <IconButton icon="delete" name="Xóa" className="red" disabled={!!busy} onClick={() => setDeleting({ ids: [b.id], samples: [b] })} />
                    </>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
          {isRowVisible(TOTALS_ROW) && total > 0 && visibleColumns.some((c) => c.k in columnTotals) && (
            <tfoot title={hasFilter ? "Tính trên mọi thư khớp bộ lọc, gồm cả các trang khác" : "Tính trên mọi thư của danh sách này, gồm cả các trang khác"}>
              <tr>
                <td colSpan={2}>Tổng</td>
                {visibleColumns.map((c) => <td key={c.k} className="right">{c.k in columnTotals && formatNumber(columnTotals[c.k] ?? 0)}</td>)}
                <td className="sticky-col" />
              </tr>
            </tfoot>
          )}
        </table>
        {!result && <p className="empty">Đang tải…</p>}
        {result && !total && !isLoading && (hasFilter || !tabCounts[tab]) && (
          <p className="empty">
            {hasFilter ? "Không có thư bảo lãnh nào khớp bộ lọc."
              : isDeleted ? "Chưa có thư bảo lãnh nào bị xóa."
              : tab === "expired" ? "Chưa có thư bảo lãnh nào hết hạn."
              : "Chưa có thư bảo lãnh nào còn hạn. Thêm mới hoặc nhập từ file Excel đang dùng."}
          </p>
        )}
      </div>

      <div className="pagination">
        <span>{total ? `${formatNumber(offset + 1)}–${formatNumber(Math.min(offset + pageSize, total))} trong ${formatNumber(total)} dòng` : "0 dòng"}</span>
        <span className="spacer" />
        <label>
          Số dòng mỗi trang{" "}
          <select value={pageSize} onChange={(e) => { setPageSize(+e.target.value); setPage(1); }}>
            {[10, 20, 50, 100, 200].map((n) => <option key={n}>{n}</option>)}
          </select>
        </label>
        <button disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)}>Trước</button>
        <span>Trang {formatNumber(currentPage)} / {formatNumber(pageCount)}</span>
        <button disabled={currentPage >= pageCount} onClick={() => setPage(currentPage + 1)}>Sau</button>
      </div>

      {editing && <GuaranteeForm initial={editing} defaultRecipients={p.settings?.recipients ?? []} notify={p.notify} onClose={() => setEditing(null)} onDeleted={() => selectRows([editing], false)} />}

      {copying && (
        <Modal
          title="Tạo bản sao thư bảo lãnh?"
          keepOnEscape={!!busy}
          onClose={() => setCopying(null)}
          error={dialogError}
          actions={
            <>
              <button disabled={!!busy} onClick={() => setCopying(null)}>Hủy</button>
              <Button autoFocus className="primary" loading={busy === "copy"} onClick={duplicate}>{busy === "copy" ? "Đang tạo…" : "Tạo bản sao"}</Button>
            </>
          }
        >
          <p><b>{shortName(copying)}</b></p>
          <p>Bản sao có đủ nội dung và lịch nhắc của thư này, được thêm ngay vào danh sách rồi mở ra để bạn sửa.</p>
        </Modal>
      )}

      {deleting && (
        <DeleteDialog
          ids={deleting.ids}
          samples={deleting.samples}
          permanent={isDeleted}
          notify={p.notify}
          onClose={() => setDeleting(null)}
          onDone={() => { clearSelection(); setDeleting(null); }}
        />
      )}

      {exportOpen && (
        <Modal title="Xuất Excel" onClose={() => setExportOpen(false)} actions={<button onClick={() => setExportOpen(false)}>Hủy</button>}>
          <div className="choices">
            <button onClick={() => exportFile("all")}>Tất cả, gồm còn hạn và hết hạn<span>{formatNumber(bookTotal)} dòng</span></button>
            <button disabled={!tabCounts[tab]} onClick={() => exportFile(tab as "active" | "expired")}>
              Tất cả của tab {TAB_NAMES[tab]}<span>{formatNumber(tabCounts[tab])} dòng</span>
            </button>
            <button disabled={!checkedIds.size} onClick={() => exportFile("selected")}>Các hàng đang chọn<span>{formatNumber(checkedIds.size)} dòng</span></button>
          </div>
        </Modal>
      )}

      {importPreview && (
        <Modal
          title="Nhập từ Excel"
          width={560}
          keepOnEscape={!!busy}
          onClose={() => setImportPreview(null)}
          error={dialogError}
          actions={
            <>
              <button disabled={!!busy} onClick={() => setImportPreview(null)}>Hủy</button>
              <Button className="primary" loading={busy === "import"} disabled={!importPreview.new_guarantees.length} onClick={confirmImport}>
                {busy === "import" ? "Đang nhập…" : `Nhập ${formatNumber(importPreview.new_guarantees.length)} dòng`}
              </Button>
            </>
          }
        >
          <p>Đọc được <b>{formatNumber(importPreview.new_guarantees.length)}</b> thư bảo lãnh mới.</p>
          <label className="checkbox-row">
            <input type="checkbox" checked={addDefaults} disabled={!!busy} onChange={(e) => setAddDefaults(e.target.checked)} />
            Đặt mặc định 3 lần nhắc cho các dòng này
          </label>
          {withoutReminders > 0 && !addDefaults && <p>{formatNumber(withoutReminders)} dòng không có lịch nhắc trong file, sẽ không được nhắc hạn.</p>}
          {importPreview.new_values.length > 0 && (
            <>
              <p>{formatNumber(importPreview.new_values.length)} giá trị chưa có, sẽ được thêm vào trang Danh mục:</p>
              <FileLines list={importPreview.new_values} />
            </>
          )}
          {importPreview.errors.length > 0 && (
            <>
              <p className="error">{formatNumber(importPreview.errors.length)} dòng lỗi, sẽ không được nhập:</p>
              <FileLines list={importPreview.errors} />
            </>
          )}
          {importPreview.duplicates.length > 0 && (
            <>
              <p>{formatNumber(importPreview.duplicates.length)} dòng đã có trong sổ (trùng số thư bảo lãnh), sẽ bỏ qua:</p>
              <FileLines list={importPreview.duplicates} />
            </>
          )}
        </Modal>
      )}
    </main>
  );
}

/** Only the first 200 lines, so a huge file does not freeze the UI. */
const FileLines = ({ list }: { list: string[] }) => (
  <ul className="result-list">
    {list.slice(0, 200).map((s) => <li key={s}>{s}</li>)}
    {list.length > 200 && <li>và {formatNumber(list.length - 200)} dòng khác</li>}
  </ul>
);
