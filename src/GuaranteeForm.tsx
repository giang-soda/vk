import { useEffect, useState } from "react";
import { type Guarantee, type Category, type Reminder, GUARANTEE_TYPE, expiryWarning, shiftReminders, call, formatNumber, formatRate, todayIso, isoDateTime, depositOf, defaultReminders, longDate, newReminder } from "./api";
import { Modal, FORM_ERROR, CategoryInput, EmailInput, TimeInput, DateInput, Field, focusFirstInvalid } from "./common";
import { DeleteDialog } from "./DeleteDialog";

export const emptyGuarantee = (): Guarantee => ({
  id: 0, contract_no: "", customer: "", project: "", categories: {}, bank: "", guarantee_no: "",
  issue_date: null, amount: 0, deposit_rate: 0, expiry_date: "", needs_renewal: false,
  next_reminder_at: null, note: "", emails: [], reminders: [], deleted_at: null,
});

/** Status codes as stored in the database. */
const MAIL_STATUS: Record<string, string> = {
  cho: "chờ gửi", da_gui: "đã gửi", loi: "lỗi, sẽ gửi lại", that_bai: "gửi thất bại", gop: "gộp vào lần sau", bo_qua: "bỏ qua",
};
const DIALOG_STATUS: Record<string, string> = {
  cho: "chờ hiện", dang_hien: "đang hiện", nhac_lai: "hẹn nhắc lại", da_xem: "đã xem", gop: "gộp vào lần sau", bo_qua: "bỏ qua",
};

/** Deleted guarantees no longer send or show anything. */
const DELETED_MAIL_STATUS: Record<string, string> = { ...MAIL_STATUS, cho: "chưa gửi", loi: "gửi lỗi" };
const DELETED_DIALOG_STATUS: Record<string, string> = { ...DIALOG_STATUS, cho: "chưa hiện", dang_hien: "đã hiện", nhac_lai: "đã hiện" };

/** Reminders of deleted guarantees are stored separately and have no id. */
function statusText(n: Reminder, isDeleted: boolean) {
  const saved = n.id || isDeleted;
  if (saved && n.mail_status === "bo_qua") return "Đã qua khi lưu, không nhắc";
  if (saved && !(n.mail_status === "cho" && n.dialog_status === "cho"))
    return `Mail: ${(isDeleted ? DELETED_MAIL_STATUS : MAIL_STATUS)[n.mail_status]} · Thông báo: ${(isDeleted ? DELETED_DIALOG_STATUS : DIALOG_STATUS)[n.dialog_status]}`;
  if (isDeleted) return "Ngừng nhắc vì thư đã xóa";
  return n.remind_at <= isoDateTime(new Date()) && !n.id ? "Đã qua, sẽ không nhắc" : "Chờ đến giờ";
}

const isComplete = (n: Reminder) => /^\d{4}-\d\d-\d\dT\d\d:\d\d$/.test(n.remind_at);
/** Keep in sync with MAX_NOTE_CHARS in db/guarantee.rs. */
const MAX_NOTE_CHARS = 1000;

/** Each reminder row has its own key, so removing one does not mix up the inputs of the others. */
type ReminderRow = Reminder & { key: number };
let lastRowKey = 0;
const toRow = (n: Reminder): ReminderRow => ({ ...n, key: ++lastRowKey });

/** Add and edit. Deleted guarantees (with `deleted_at`) are read-only. */
export function GuaranteeForm(p: { initial: Guarantee; defaultRecipients: string[]; notify: (s: string) => void; onClose: () => void; onDeleted?: () => void }) {
  const isReadOnly = p.initial.deleted_at !== null;
  const [b, setB] = useState(p.initial);
  const [reminders, setReminders] = useState(() => p.initial.reminders.map(toRow));
  const [baseExpiry, setBaseExpiry] = useState(p.initial.expiry_date);
  const [rateText, setRateText] = useState(String(p.initial.deposit_rate));
  /** Inputs with unreadable text; each shows its own error. */
  const [invalidFields, setInvalidFields] = useState<Record<string, boolean>>({});
  /** Inputs that lost focus and may show their error. */
  const [touchedFields, setTouchedFields] = useState<Record<string, boolean>>({});
  const [submitted, setSubmitted] = useState(false);
  const [saveError, setSaveError] = useState("");
  const [askNoReminders, setAskNoReminders] = useState(false);
  const [askDelete, setAskDelete] = useState(false);
  const [saving, setSaving] = useState(false);
  const [categoryList, setCategoryList] = useState<Category[]>([]);
  const [suggestions, setSuggestions] = useState<Record<string, string[]>>({});
  useEffect(() => {
    call<typeof suggestions>("suggestions").then(setSuggestions, () => {});
    call<Category[]>("list_categories", { withCounts: false }).then(setCategoryList, (e) => setSaveError(`Không đọc được danh mục: ${e}`));
  }, []);

  const patch = (x: Partial<Guarantee>) => setB((c) => ({ ...c, ...x }));
  const markInvalid = (k: string) => (s: boolean) => setInvalidFields((c) => (!!c[k] === s ? c : { ...c, [k]: s }));

  const rate = Number(rateText.trim().replace(",", ".") || 0);
  const rateValid = rate >= 0 && rate <= 100;
  const error: Record<string, string> = {};
  if (![b.contract_no, b.customer, b.guarantee_no].some((s) => s.trim()))
    error.contract_no = "Nhập ít nhất một trong các mục: Số HĐ, Khách hàng, Số thư bảo lãnh";
  if (!rateValid) error.deposit_rate = "Tỷ lệ ký quỹ phải là số từ 0 đến 100";
  if (!b.expiry_date && !invalidFields.expiry_date) error.expiry_date = "Chưa nhập ngày hết hạn";
  if (b.issue_date && b.expiry_date && b.issue_date > b.expiry_date)
    error.issue_date = "Ngày phát hành đang sau ngày hết hạn";
  const noteLength = [...b.note.trim()].length;
  const noteCounter = `${formatNumber(noteLength)}/${formatNumber(MAX_NOTE_CHARS)} ký tự`;
  if (noteLength > MAX_NOTE_CHARS) error.note = `Ghi chú quá dài: ${noteCounter}`;
  const remindersIncomplete = reminders.some((n) => !isComplete(n));
  const hasError = Object.keys(error).length > 0 || Object.values(invalidFields).some(Boolean) || remindersIncomplete;
  const errorFor = (k: string) => (submitted || touchedFields[k] ? error[k] : undefined);
  const blurProps = (k: string) => ({ onBlur: () => setTouchedFields((c) => ({ ...c, [k]: true })) });

  const textField = (k: "contract_no" | "customer" | "project" | "bank" | "guarantee_no", label: string) => (
    <Field label={label} error={submitted ? error[k] : undefined}>
      <input value={b[k]} list={`suggest-${k}`} onChange={(e) => patch({ [k]: e.target.value })} />
    </Field>
  );

  const changeExpiry = (iso: string | null) => {
    // A schedule that still matches the defaults moves with the new expiry date.
    const shifted = iso && reminders.length && baseExpiry && shiftReminders(reminders, baseExpiry, iso);
    if (shifted) setReminders(shifted.map(toRow));
    if (iso) setBaseExpiry(iso);
    patch({ expiry_date: iso ?? "" });
  };
  const applyDefaults = () => {
    // Keep the status of times that already exist.
    setReminders(defaultReminders(b.expiry_date).map((n) => reminders.find((x) => x.remind_at === n.remind_at) ?? toRow(n)));
    setBaseExpiry(b.expiry_date);
  };

  const save = async (skipReminderCheck = false) => {
    setSaveError("");
    setSubmitted(true);
    if (hasError) return focusFirstInvalid();
    if (!reminders.length && b.expiry_date >= todayIso() && !skipReminderCheck) return setAskNoReminders(true);
    setSaving(true);
    try {
      await call("save_guarantee", { b: { ...b, deposit_rate: rate, reminders } });
      p.onClose();
    } catch (e) {
      setSaveError(`Không lưu được: ${e}`);
      setSaving(false);
    }
  };

  const warning = !isReadOnly && b.expiry_date && expiryWarning(b.expiry_date);

  return (
    <Modal
      title={isReadOnly ? "Chi tiết thư bảo lãnh đã xóa" : b.id ? "Sửa thư bảo lãnh" : "Thêm thư bảo lãnh"}
      width={860}
      keepOnEscape={!isReadOnly}
      onClose={p.onClose}
      error={submitted && hasError ? FORM_ERROR : saveError}
      actions={
        isReadOnly ? (
          <button onClick={p.onClose}>Đóng</button>
        ) : (
          <>
            {b.id > 0 && <button className="red" disabled={saving} onClick={() => setAskDelete(true)}>Xóa</button>}
            <button onClick={p.onClose}>Hủy</button>
            <button className="primary" disabled={saving} onClick={() => save()}>Lưu</button>
          </>
        )
      }
    >
      <fieldset className="form-body" disabled={isReadOnly}>
      {(["customer", "project", "bank"] as const).map((k) => (
        <datalist key={k} id={`suggest-${k}`}>
          {suggestions[k]?.map((v) => <option key={v} value={v} />)}
        </datalist>
      ))}
      <h3>Thông tin HĐ làm bảo lãnh</h3>
      <div className="form-grid">
        {textField("contract_no", "Số HĐ")}
        {textField("customer", "Khách hàng")}
        {textField("project", "Dự án")}
      </div>

      <h3>Thông tin thư bảo lãnh phát hành</h3>
      <div className="form-grid">
        <CategoryInput
          label="Loại bảo lãnh"
          category={categoryList.find((d) => d.key === GUARANTEE_TYPE)}
          value={b.categories[GUARANTEE_TYPE] ?? []}
          onChange={(s) => patch({ categories: { ...b.categories, [GUARANTEE_TYPE]: s } })}
        />
        {textField("bank", "Ngân hàng phát hành")}
        {textField("guarantee_no", "Số thư bảo lãnh")}
        <Field label="Ngày phát hành" error={error.issue_date} hint={b.issue_date && longDate(b.issue_date)}>
          <DateInput value={b.issue_date} onChange={(d) => patch({ issue_date: d })} onInvalidChange={markInvalid("issue_date")} />
        </Field>
        <Field label="Giá trị">
          <input
            className="number"
            inputMode="numeric"
            value={b.amount ? formatNumber(b.amount) : ""}
            placeholder="0"
            onChange={(e) => patch({ amount: Number(e.target.value.replace(/\D/g, "").slice(0, 15)) })}
          />
        </Field>
        <Field
          label="Tỷ lệ ký quỹ (%)"
          error={errorFor("deposit_rate")}
          hint={rateValid && `Số tiền ký quỹ: ${formatNumber(depositOf({ amount: b.amount, deposit_rate: rate }))} (${formatRate(rate)})`}
        >
          <input className="number" inputMode="decimal" value={rateText} onChange={(e) => setRateText(e.target.value)} {...blurProps("deposit_rate")} />
        </Field>
      </div>

      <h3>Thông tin gia hạn</h3>
      <div className="form-grid">
        <Field label="Ngày hết hạn" required error={errorFor("expiry_date")} hint={b.expiry_date && <>{longDate(b.expiry_date)}{warning && <span className="error days-left">{warning}</span>}</>}>
          <span {...blurProps("expiry_date")}>
            <DateInput value={b.expiry_date || null} onChange={changeExpiry} onInvalidChange={markInvalid("expiry_date")} />
          </span>
        </Field>
        <label className="checkbox-row">
          <input type="checkbox" checked={b.needs_renewal} onChange={(e) => patch({ needs_renewal: e.target.checked })} />
          Có phải gia hạn
        </label>
      </div>

      <h3>Lịch nhắc</h3>
      <div className="row">
        <button type="button" disabled={!b.expiry_date} title={b.expiry_date ? "" : "Nhập ngày hết hạn trước"} onClick={applyDefaults}>
          Đặt mặc định 3 lần nhắc
        </button>
        <button type="button" onClick={() => setReminders([...reminders, toRow(newReminder(`${b.expiry_date || todayIso()}T09:00`))])}>
          Thêm lần nhắc
        </button>
        <small>Mặc định: 09:00 trước ngày hết hạn 12, 11 và 10 ngày.</small>
      </div>
      {reminders.length > 0 && (
        <ul className="reminder-list">
          {reminders.map((n) => {
            const [d, g] = n.remind_at.split("T");
            const update = (t: string) => setReminders((c) => c.map((x) => (x.key === n.key ? { ...newReminder(t), key: n.key } : x)));
            const missing = submitted && !isComplete(n);
            return (
              <li key={n.key}>
                <DateInput label="Ngày nhắc" missing={missing && !d} value={d || null} onChange={(x) => update(`${x ?? ""}T${g}`)} />
                {/* For a disabled type="time" input the browser also shows seconds. */}
                {isReadOnly
                  ? <input className="time-input" aria-label="Giờ nhắc" value={g} readOnly />
                  : <TimeInput label="Giờ nhắc" missing={missing && !g} initial={g} onChange={(x) => update(`${d}T${x}`)} />}
                {missing || !isComplete(n)
                  ? <small className="error">{missing ? "Nhập đủ ngày và giờ nhắc" : ""}</small>
                  : <small title={n.mail_error ?? undefined}>{statusText(n, isReadOnly)}</small>}
                <button type="button" className="subtle" onClick={() => setReminders(reminders.filter((x) => x.key !== n.key))}>Bỏ</button>
              </li>
            );
          })}
        </ul>
      )}

      <h3>Nhận thông báo và ghi chú</h3>
      <EmailInput
        label="Email nhận thêm"
        value={b.emails}
        onChange={(emails) => patch({ emails })}
        onInvalidChange={markInvalid("email")}
        hint={
          p.defaultRecipients.length
            ? `Ngoài email mặc định trong Cấu hình (${p.defaultRecipients.join(", ")}), các email này cũng nhận thông báo.`
            : "Các email này nhận thông báo cùng với email mặc định trong Cấu hình (hiện chưa có email mặc định)."
        }
      />
      <Field label="Ghi chú" error={error.note} hint={noteCounter}>
        <textarea rows={3} value={b.note} onChange={(e) => patch({ note: e.target.value })} />
      </Field>
      </fieldset>

      {askDelete && (
        <DeleteDialog
          ids={[b.id]}
          samples={[p.initial]}
          notify={p.notify}
          onClose={() => setAskDelete(false)}
          onDone={() => { p.onDeleted?.(); p.onClose(); }}
        />
      )}
      {askNoReminders && (
        <Modal
          title="Chưa có lịch nhắc"
          onClose={() => setAskNoReminders(false)}
          actions={
            <>
              <button onClick={() => { setAskNoReminders(false); save(true); }}>Vẫn lưu, không nhắc</button>
              <button className="primary" onClick={() => { setAskNoReminders(false); applyDefaults(); }}>Đặt mặc định 3 lần nhắc</button>
            </>
          }
        >
          <p>Thư bảo lãnh này chưa có lần nhắc nào nên sẽ không có thông báo khi gần hết hạn.</p>
        </Modal>
      )}
    </Modal>
  );
}
